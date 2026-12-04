use super::ffi;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::ffi::{c_char, c_int, c_void, CString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const CUSTOM_AVIO_BUFFER_SIZE: usize = 64 * 1024;
const MAX_THUMBNAIL_WIDTH: i32 = 480;
const MAX_THUMBNAIL_HEIGHT: i32 = 360;
const MAX_SOURCE_DIMENSION: i32 = 16_384;
const MAX_READ_PACKETS: usize = 600;
const MAX_CANDIDATE_FRAMES: usize = 4;
const MIN_LUMA_THRESHOLD: u64 = 12;

pub(crate) enum ThumbnailSource {
    File(PathBuf),
    CustomAvio(crate::media_gateway::FfmpegAvioInput),
}

#[inline]
const fn averror_eagain() -> c_int {
    -(libc::EAGAIN as c_int)
}

pub(crate) fn extract_video_thumbnail_png(
    source: ThumbnailSource,
    cancelled: Arc<AtomicBool>,
) -> Result<Vec<u8>, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Thumbnail extraction was cancelled".to_string());
    }

    if let ThumbnailSource::File(ref path) = source {
        let meta = std::fs::metadata(path)
            .map_err(|e| format!("Local media file is unavailable: {e}"))?;
        if !meta.is_file() || meta.len() == 0 {
            return Err("Thumbnail source is not a non-empty regular file".to_string());
        }
    } else if matches!(source, ThumbnailSource::CustomAvio(_)) {
        super::remux::ensure_network_ready()?;
    }

    let input = ThumbnailInput::open(source, cancelled.clone())?;
    let (stream_index, stream) = unsafe { first_video_stream(input.raw) }
        .ok_or_else(|| "FFmpeg found no decodable video stream".to_string())?;

    let codecpar = unsafe { (*stream).codecpar };
    let codec_id = unsafe { (*codecpar).codec_id };
    let codec = unsafe { ffi::avcodec_find_decoder(codec_id) };
    if codec.is_null() {
        return Err(format!("FFmpeg found no decoder for codec id {codec_id}"));
    }

    let codec_ctx = CodecContextGuard::new(codec)?;
    let params_result = unsafe { ffi::avcodec_parameters_to_context(codec_ctx.raw, codecpar) };
    if params_result < 0 {
        return Err(format!(
            "FFmpeg could not copy video codec parameters: {}",
            error_message(params_result)
        ));
    }

    let open_codec_result = unsafe { ffi::avcodec_open2(codec_ctx.raw, codec, ptr::null_mut()) };
    if open_codec_result < 0 {
        return Err(format!(
            "FFmpeg could not open video decoder: {}",
            error_message(open_codec_result)
        ));
    }

    seek_to_representative_offset(input.raw, codec_ctx.raw);

    let mut packet = PacketGuard::new()?;
    let mut frame = FrameGuard::new()?;
    let mut best_candidate: Option<(u32, u32, Vec<u8>, u64)> = None;
    let mut candidate_count = 0usize;

    for _ in 0..MAX_READ_PACKETS {
        if cancelled.load(Ordering::Acquire) {
            return Err("Thumbnail extraction was cancelled".to_string());
        }

        unsafe { ffi::av_packet_unref(packet.raw) };
        let read_result = unsafe { ffi::av_read_frame(input.raw, packet.raw) };
        if read_result == ffi::AVERROR_EOF {
            break;
        }
        if read_result == ffi::AVERROR_EXIT {
            return Err("Thumbnail extraction was cancelled".to_string());
        }
        if read_result < 0 {
            if best_candidate.is_some() {
                break;
            }
            return Err(format!(
                "FFmpeg failed while reading video packets: {}",
                error_message(read_result)
            ));
        }

        if unsafe { (*packet.raw).stream_index } != stream_index {
            continue;
        }

        let send_result = unsafe { ffi::avcodec_send_packet(codec_ctx.raw, packet.raw) };
        if send_result < 0 && send_result != averror_eagain() {
            continue;
        }

        if let Some(rgb_png) = receive_decoded_candidates(
            codec_ctx.raw,
            frame.raw,
            &cancelled,
            &mut best_candidate,
            &mut candidate_count,
        )? {
            return Ok(rgb_png);
        }
    }

    // Flush the decoder in case single-frame streams (or B-frame reorder queues) hold a frame.
    if !cancelled.load(Ordering::Acquire) {
        let _ = unsafe { ffi::avcodec_send_packet(codec_ctx.raw, ptr::null()) };
        if let Some(rgb_png) = receive_decoded_candidates(
            codec_ctx.raw,
            frame.raw,
            &cancelled,
            &mut best_candidate,
            &mut candidate_count,
        )? {
            return Ok(rgb_png);
        }
    }

    if let Some((width, height, rgb, _)) = best_candidate {
        return encode_rgb24_png(width, height, &rgb);
    }

    Err("FFmpeg did not decode any video frames".to_string())
}

fn seek_to_representative_offset(
    format_ctx: *mut ffi::AVFormatContext,
    codec_ctx: *mut ffi::AVCodecContext,
) {
    let duration = unsafe { (*format_ctx).duration };
    if duration == ffi::AV_NOPTS_VALUE || duration <= 2_000_000 {
        return;
    }

    let offset = (duration / 10).clamp(1_000_000, 12_000_000);
    let start_time = unsafe { (*format_ctx).start_time };
    let origin = if start_time == ffi::AV_NOPTS_VALUE {
        0
    } else {
        start_time
    };
    let target = origin.saturating_add(offset);
    let seek_result =
        unsafe { ffi::av_seek_frame(format_ctx, -1, target, ffi::AVSEEK_FLAG_BACKWARD) };
    if seek_result >= 0 {
        unsafe { ffi::avcodec_flush_buffers(codec_ctx) };
    }
}

fn receive_decoded_candidates(
    codec_ctx: *mut ffi::AVCodecContext,
    frame: *mut ffi::AVFrame,
    cancelled: &AtomicBool,
    best_candidate: &mut Option<(u32, u32, Vec<u8>, u64)>,
    candidate_count: &mut usize,
) -> Result<Option<Vec<u8>>, String> {
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Thumbnail extraction was cancelled".to_string());
        }

        unsafe { ffi::av_frame_unref(frame) };
        let recv_result = unsafe { ffi::avcodec_receive_frame(codec_ctx, frame) };
        if recv_result == averror_eagain() || recv_result == ffi::AVERROR_EOF {
            return Ok(None);
        }
        if recv_result < 0 {
            return Ok(None);
        }

        let Some((width, height, rgb)) = scale_frame_to_rgb24(frame)? else {
            continue;
        };
        let avg_luma = sample_average_luma_rgb24(&rgb);
        *candidate_count += 1;

        if avg_luma >= MIN_LUMA_THRESHOLD || *candidate_count >= MAX_CANDIDATE_FRAMES {
            if avg_luma >= MIN_LUMA_THRESHOLD {
                return encode_rgb24_png(width, height, &rgb).map(Some);
            }
            if let Some((best_w, best_h, best_rgb, best_luma)) = best_candidate.take() {
                if best_luma > avg_luma {
                    return encode_rgb24_png(best_w, best_h, &best_rgb).map(Some);
                }
            }
            return encode_rgb24_png(width, height, &rgb).map(Some);
        }

        let replace_best = best_candidate
            .as_ref()
            .is_none_or(|(_, _, _, prev_luma)| avg_luma > *prev_luma);
        if replace_best {
            *best_candidate = Some((width, height, rgb, avg_luma));
        }
    }
}

fn scale_frame_to_rgb24(frame: *mut ffi::AVFrame) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    let src_w = unsafe { (*frame).width };
    let src_h = unsafe { (*frame).height };
    let src_fmt = unsafe { (*frame).format };

    if src_w <= 0
        || src_h <= 0
        || src_w > MAX_SOURCE_DIMENSION
        || src_h > MAX_SOURCE_DIMENSION
        || src_fmt < 0
    {
        return Ok(None);
    }

    let (dst_w, dst_h) = compute_thumbnail_dimensions(
        src_w,
        src_h,
        MAX_THUMBNAIL_WIDTH,
        MAX_THUMBNAIL_HEIGHT,
    );
    let rgb24_fmt = unsafe { ffi::av_get_pix_fmt(b"rgb24\0".as_ptr().cast::<c_char>()) };
    if rgb24_fmt < 0 {
        return Err("FFmpeg rgb24 pixel format is unavailable".to_string());
    }

    let sws = SwsGuard::new(src_w, src_h, src_fmt, dst_w, dst_h, rgb24_fmt)?;
    let stride = (dst_w as usize)
        .checked_mul(3)
        .ok_or_else(|| "Thumbnail stride overflow".to_string())?;
    let total_bytes = stride
        .checked_mul(dst_h as usize)
        .ok_or_else(|| "Thumbnail buffer size overflow".to_string())?;
    let mut rgb = vec![0u8; total_bytes];

    let mut dst_slices = [
        rgb.as_mut_ptr(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null_mut(),
    ];
    let dst_strides = [stride as c_int, 0, 0, 0];

    let scaled_rows = unsafe {
        ffi::sws_scale(
            sws.raw,
            (*frame).data.as_ptr().cast::<*const u8>(),
            (*frame).linesize.as_ptr(),
            0,
            src_h,
            dst_slices.as_mut_ptr().cast_const(),
            dst_strides.as_ptr(),
        )
    };
    if scaled_rows <= 0 {
        return Ok(None);
    }

    Ok(Some((dst_w as u32, dst_h as u32, rgb)))
}

pub(crate) fn compute_thumbnail_dimensions(
    src_w: i32,
    src_h: i32,
    max_w: i32,
    max_h: i32,
) -> (i32, i32) {
    let safe_src_w = src_w.max(2) as f64;
    let safe_src_h = src_h.max(2) as f64;
    let scale = (max_w as f64 / safe_src_w)
        .min(max_h as f64 / safe_src_h)
        .min(1.0);
    let mut dst_w = ((safe_src_w * scale).round() as i32).clamp(2, max_w);
    let mut dst_h = ((safe_src_h * scale).round() as i32).clamp(2, max_h);
    dst_w = (dst_w & !1).max(2);
    dst_h = (dst_h & !1).max(2);
    (dst_w, dst_h)
}

fn sample_average_luma_rgb24(rgb: &[u8]) -> u64 {
    let pixel_count = rgb.len() / 3;
    if pixel_count == 0 {
        return 0;
    }
    let step = (pixel_count / 64).max(1);
    let mut sum = 0u64;
    let mut samples = 0u64;
    for idx in (0..pixel_count).step_by(step) {
        let base = idx * 3;
        let r = u64::from(rgb[base]);
        let g = u64::from(rgb[base + 1]);
        let b = u64::from(rgb[base + 2]);
        sum += (r * 299 + g * 587 + b * 114) / 1000;
        samples += 1;
    }
    sum.checked_div(samples).unwrap_or(0)
}

pub(crate) fn encode_rgb24_png(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("PNG dimensions must be positive".to_string());
    }
    let row_bytes = (width as usize)
        .checked_mul(3)
        .ok_or_else(|| "PNG row length overflow".to_string())?;
    let expected_len = row_bytes
        .checked_mul(height as usize)
        .ok_or_else(|| "PNG buffer size overflow".to_string())?;
    if rgb.len() != expected_len {
        return Err("RGB24 buffer size does not match PNG dimensions".to_string());
    }

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    for y in 0..(height as usize) {
        encoder
            .write_all(&[0u8])
            .map_err(|e| format!("PNG filter write failed: {e}"))?;
        let start = y * row_bytes;
        encoder
            .write_all(&rgb[start..start + row_bytes])
            .map_err(|e| format!("PNG pixel write failed: {e}"))?;
    }
    let compressed = encoder
        .finish()
        .map_err(|e| format!("PNG zlib compression failed: {e}"))?;

    let mut out = Vec::with_capacity(8 + 25 + 12 + compressed.len() + 12);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // color type RGB
    ihdr[10] = 0; // compression method
    ihdr[11] = 0; // filter method
    ihdr[12] = 0; // interlace method
    write_png_chunk(&mut out, *b"IHDR", &ihdr);
    write_png_chunk(&mut out, *b"IDAT", &compressed);
    write_png_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_ieee(&chunk_type, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

const fn build_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            if (c & 1) != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = build_crc32_table();

fn crc32_ieee(prefix: &[u8], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in prefix.iter().chain(data.iter()) {
        crc = CRC32_TABLE[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

// Note: Drop order matters (`raw` -> `custom_io` -> `_cancelled`) so FFmpeg closes the
// format context before freeing the custom AVIO buffer or dropping the interrupt Arc.
struct ThumbnailInput {
    raw: *mut ffi::AVFormatContext,
    custom_io: Option<CustomInputIo>,
    _cancelled: Arc<AtomicBool>,
}

struct CustomInputIo {
    raw: *mut ffi::AVIOContext,
    source: *mut crate::media_gateway::FfmpegByteStream,
}

impl ThumbnailInput {
    fn open(source: ThumbnailSource, cancelled: Arc<AtomicBool>) -> Result<Self, String> {
        let mut raw = unsafe { ffi::avformat_alloc_context() };
        if raw.is_null() {
            return Err("FFmpeg could not allocate an input context".to_string());
        }
        unsafe {
            (*raw).interrupt_callback = ffi::AVIOInterruptCB {
                callback: Some(interrupt_callback),
                opaque: Arc::as_ptr(&cancelled).cast_mut().cast(),
            };
        }

        let (c_url, custom_io) = match source {
            ThumbnailSource::File(path) => (Some(path_to_cstring(&path)?), None),
            ThumbnailSource::CustomAvio(avio_input) => {
                let byte_stream = match avio_input.open(cancelled.clone()) {
                    Ok(stream) => stream,
                    Err(error) => {
                        unsafe { ffi::avformat_free_context(raw) };
                        return Err(error);
                    }
                };
                let custom_io = match attach_custom_input_io(raw, byte_stream) {
                    Ok(io) => io,
                    Err(error) => {
                        unsafe { ffi::avformat_free_context(raw) };
                        return Err(error);
                    }
                };
                (None, Some(custom_io))
            }
        };

        let mut options = ptr::null_mut();
        let url_ptr = c_url.as_ref().map_or(ptr::null(), |path| path.as_ptr());
        let open_result =
            unsafe { ffi::avformat_open_input(&mut raw, url_ptr, ptr::null(), &mut options) };
        unsafe { ffi::av_dict_free(&mut options) };
        if open_result < 0 {
            if !raw.is_null() {
                unsafe { ffi::avformat_close_input(&mut raw) };
            }
            if let Some(io) = custom_io {
                drop_custom_input_io(io);
            }
            return Err(format!(
                "FFmpeg could not open video input: {}",
                error_message(open_result)
            ));
        }

        let info_result = unsafe { ffi::avformat_find_stream_info(raw, ptr::null_mut()) };
        if info_result < 0 {
            unsafe { ffi::avformat_close_input(&mut raw) };
            if let Some(io) = custom_io {
                drop_custom_input_io(io);
            }
            return Err(format!(
                "FFmpeg could not probe video stream info: {}",
                error_message(info_result)
            ));
        }

        Ok(Self {
            raw,
            custom_io,
            _cancelled: cancelled,
        })
    }
}

impl Drop for ThumbnailInput {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::avformat_close_input(&mut self.raw) };
        }
        if let Some(custom_io) = self.custom_io.take() {
            drop_custom_input_io(custom_io);
        }
    }
}

struct CodecContextGuard {
    raw: *mut ffi::AVCodecContext,
}

impl CodecContextGuard {
    fn new(codec: *const ffi::AVCodec) -> Result<Self, String> {
        let raw = unsafe { ffi::avcodec_alloc_context3(codec) };
        (!raw.is_null())
            .then_some(Self { raw })
            .ok_or_else(|| "FFmpeg could not allocate a decoder context".to_string())
    }
}

impl Drop for CodecContextGuard {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::avcodec_free_context(&mut self.raw) };
        }
    }
}

struct PacketGuard {
    raw: *mut ffi::AVPacket,
}

impl PacketGuard {
    fn new() -> Result<Self, String> {
        let raw = unsafe { ffi::av_packet_alloc() };
        (!raw.is_null())
            .then_some(Self { raw })
            .ok_or_else(|| "FFmpeg could not allocate a packet".to_string())
    }
}

impl Drop for PacketGuard {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::av_packet_free(&mut self.raw) };
        }
    }
}

struct FrameGuard {
    raw: *mut ffi::AVFrame,
}

impl FrameGuard {
    fn new() -> Result<Self, String> {
        let raw = unsafe { ffi::av_frame_alloc() };
        (!raw.is_null())
            .then_some(Self { raw })
            .ok_or_else(|| "FFmpeg could not allocate a frame".to_string())
    }
}

impl Drop for FrameGuard {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::av_frame_free(&mut self.raw) };
        }
    }
}

struct SwsGuard {
    raw: *mut c_void,
}

impl SwsGuard {
    fn new(
        src_w: c_int,
        src_h: c_int,
        src_fmt: c_int,
        dst_w: c_int,
        dst_h: c_int,
        dst_fmt: c_int,
    ) -> Result<Self, String> {
        let raw = unsafe {
            ffi::sws_getContext(
                src_w,
                src_h,
                src_fmt,
                dst_w,
                dst_h,
                dst_fmt,
                ffi::SWS_BILINEAR,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        (!raw.is_null())
            .then_some(Self { raw })
            .ok_or_else(|| "FFmpeg could not create an image scaler".to_string())
    }
}

impl Drop for SwsGuard {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::sws_freeContext(self.raw) };
        }
    }
}

unsafe fn first_video_stream(
    context: *mut ffi::AVFormatContext,
) -> Option<(c_int, *mut ffi::AVStream)> {
    for index in 0..(*context).nb_streams as usize {
        let stream = *(*context).streams.add(index);
        if !stream.is_null()
            && !(*stream).codecpar.is_null()
            && (*(*stream).codecpar).codec_type == ffi::AVMEDIA_TYPE_VIDEO
            && (*(*stream).codecpar).codec_id != 0
        {
            return Some((index as c_int, stream));
        }
    }
    None
}

fn path_to_cstring(path: &Path) -> Result<CString, String> {
    let text = path.to_string_lossy();
    CString::new(text.as_ref()).map_err(|_| "Media file path contains a NUL byte".to_string())
}

fn attach_custom_input_io(
    format_context: *mut ffi::AVFormatContext,
    source: crate::media_gateway::FfmpegByteStream,
) -> Result<CustomInputIo, String> {
    let buffer = unsafe { ffi::av_malloc(CUSTOM_AVIO_BUFFER_SIZE) }.cast::<u8>();
    if buffer.is_null() {
        return Err("FFmpeg could not allocate an input buffer".to_string());
    }
    let source = Box::into_raw(Box::new(source));
    let io = unsafe {
        ffi::avio_alloc_context(
            buffer,
            CUSTOM_AVIO_BUFFER_SIZE as c_int,
            0,
            source.cast(),
            Some(read_packet),
            None,
            Some(seek_input),
        )
    };
    if io.is_null() {
        unsafe {
            drop(Box::from_raw(source));
            ffi::av_free(buffer.cast());
        }
        return Err("FFmpeg could not create a custom input stream".to_string());
    }
    unsafe {
        (*format_context).pb = io;
        (*format_context).flags |= ffi::AVFMT_FLAG_CUSTOM_IO;
    }
    Ok(CustomInputIo { raw: io, source })
}

fn drop_custom_input_io(custom_io: CustomInputIo) {
    let mut io = custom_io.raw;
    unsafe {
        ffi::avio_context_free(&mut io);
        drop(Box::from_raw(custom_io.source));
    }
}

unsafe extern "C" fn interrupt_callback(opaque: *mut c_void) -> c_int {
    let cancelled = &*opaque.cast::<AtomicBool>();
    cancelled.load(Ordering::Acquire) as c_int
}

unsafe extern "C" fn read_packet(opaque: *mut c_void, data: *mut u8, size: c_int) -> c_int {
    if opaque.is_null() || data.is_null() || size <= 0 {
        return ffi::AVERROR_EXIT;
    }
    let source = &mut *opaque.cast::<crate::media_gateway::FfmpegByteStream>();
    let buffer = std::slice::from_raw_parts_mut(data, size as usize);
    match source.read(buffer) {
        Ok(0) => ffi::AVERROR_EOF,
        Ok(read) => read.min(c_int::MAX as usize) as c_int,
        Err(_) => ffi::AVERROR_EXIT,
    }
}

unsafe extern "C" fn seek_input(opaque: *mut c_void, offset: i64, whence: c_int) -> i64 {
    if opaque.is_null() {
        return -1;
    }
    let source = &mut *opaque.cast::<crate::media_gateway::FfmpegByteStream>();
    source.seek(offset, whence).unwrap_or(-1)
}

fn error_message(error: c_int) -> String {
    let mut buffer = [0 as c_char; 256];
    let result = unsafe { ffi::av_strerror(error, buffer.as_mut_ptr(), buffer.len()) };
    if result < 0 {
        return format!("FFmpeg error {error}");
    }
    unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::{compute_thumbnail_dimensions, encode_rgb24_png};
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    #[test]
    fn computes_even_aspect_preserving_thumbnail_dimensions() {
        assert_eq!(compute_thumbnail_dimensions(1920, 1080, 480, 360), (480, 270));
        assert_eq!(compute_thumbnail_dimensions(1080, 1920, 480, 360), (202, 360));
        assert_eq!(compute_thumbnail_dimensions(320, 240, 480, 360), (320, 240));
        assert_eq!(compute_thumbnail_dimensions(1, 1, 480, 360), (2, 2));
    }

    #[test]
    fn encodes_valid_rgb24_png_chunks() {
        let rgb = [
            255, 0, 0, 0, 255, 0,
            0, 0, 255, 255, 255, 255,
        ];
        let png = encode_rgb24_png(2, 2, &rgb).expect("should encode 2x2 PNG");
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&png[12..16], b"IHDR");
        let ihdr_len = u32::from_be_bytes(png[8..12].try_into().unwrap()) as usize;
        assert_eq!(ihdr_len, 13);

        let idat_offset = 8 + 4 + 4 + ihdr_len + 4;
        assert_eq!(&png[idat_offset + 4..idat_offset + 8], b"IDAT");
        let idat_len = u32::from_be_bytes(png[idat_offset..idat_offset + 4].try_into().unwrap()) as usize;
        let idat_data = &png[idat_offset + 8..idat_offset + 8 + idat_len];

        let mut decoder = ZlibDecoder::new(idat_data);
        let mut raw_rows = Vec::new();
        decoder.read_to_end(&mut raw_rows).unwrap();
        assert_eq!(raw_rows, vec![0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 255]);

        let iend_offset = idat_offset + 8 + idat_len + 4;
        assert_eq!(&png[iend_offset..], &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
    }
}
