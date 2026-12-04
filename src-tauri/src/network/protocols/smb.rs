use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use chrono::{DateTime, Utc};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::time::{self, Instant};
use url::Url;

use crate::store::network_connection_store::NetworkConnectionRecord;

const MDNS_MULTICAST_ADDR: &str = "224.0.0.251:5353";
const MDNS_MULTICAST_IPV4: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const SMB_SERVICE_NAME: &str = "_smb._tcp.local";
const DNS_TYPE_A: u16 = 1;
const DNS_TYPE_PTR: u16 = 12;
const DNS_TYPE_TXT: u16 = 16;
const DNS_TYPE_AAAA: u16 = 28;
const DNS_TYPE_SRV: u16 = 33;
const DNS_CLASS_IN: u16 = 0x0001;
const DNS_CLASS_IN_QU: u16 = 0x8001;

const SMB_PATH_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'[')
    .add(b']')
    .add(b'\\')
    .add(b'^')
    .add(b'|');
const SMB_USERINFO_ENCODE_SET: &AsciiSet = &SMB_PATH_ENCODE_SET
    .add(b'/')
    .add(b':')
    .add(b';')
    .add(b'@');

#[derive(Clone)]
pub struct SmbDevice {
    pub instance_name: String,
    pub location: String,
    pub friendly_name: Option<String>,
    pub server: Option<String>,
    pub service_type: String,
}

#[derive(Clone)]
pub struct SmbBrowseEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified_at: Option<String>,
}

pub struct SmbBrowseResult {
    pub path: String,
    pub entries: Vec<SmbBrowseEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedSmbConnection {
    server: String,
    share: Option<String>,
    root_path: String,
    domain: String,
    username: String,
    password: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResolvedSmbTarget {
    share: String,
    target_path: String,
    display_path: String,
}

#[derive(Clone, Default)]
struct SmbService {
    instance_name: String,
    target: Option<String>,
    port: Option<u16>,
    addresses: Vec<IpAddr>,
    txt: Vec<String>,
    source_addr: Option<IpAddr>,
}

#[derive(Debug)]
enum MdnsRecordData {
    Ptr(String),
    Srv { port: u16, target: String },
    Txt(Vec<String>),
    A(Ipv4Addr),
    Aaaa,
    Other,
}

#[derive(Debug)]
struct MdnsRecord {
    name: String,
    data: MdnsRecordData,
}

pub async fn discover_devices_with_callback<F>(
    deadline: Instant,
    mut on_device: F,
) -> Result<Vec<SmbDevice>, String>
where
    F: FnMut(SmbDevice),
{
    log::info!(
        "SMB mDNS scan started: service={}, budget={}ms",
        SMB_SERVICE_NAME,
        deadline.saturating_duration_since(Instant::now()).as_millis()
    );

    let Ok(socket) = time::timeout_at(deadline, create_mdns_socket()).await else {
        return Ok(Vec::new());
    };
    let (socket, receives_multicast) = socket?;
    let target: SocketAddr = MDNS_MULTICAST_ADDR
        .parse()
        .map_err(|e| format!("Invalid mDNS multicast address: {}", e))?;

    let Ok(query) = time::timeout_at(
        deadline,
        send_query(
            &socket,
            target,
            &[(SMB_SERVICE_NAME, DNS_TYPE_PTR)],
            !receives_multicast,
        ),
    )
    .await else {
        return Ok(Vec::new());
    };
    query?;
    log::info!(
        "SMB mDNS PTR query sent to {} (multicast_listener={})",
        MDNS_MULTICAST_ADDR,
        receives_multicast
    );

    let mut buffer = [0u8; 9000];
    let mut services: HashMap<String, SmbService> = HashMap::new();
    let mut queried_services = HashSet::new();
    let mut queried_hosts = HashSet::new();
    let mut emitted_locations = HashSet::new();
    let mut packets = 0usize;

    while Instant::now() < deadline {
        let recv = time::timeout_at(deadline, socket.recv_from(&mut buffer)).await;
        let Ok(Ok((len, addr))) = recv else {
            break;
        };
        packets += 1;

        let records = match parse_mdns_records(&buffer[..len]) {
            Ok(records) => records,
            Err(error) => {
                log::debug!("Malformed SMB mDNS response ignored: {}", error);
                continue;
            }
        };
        let mut service_queries = Vec::new();
        let mut host_queries = Vec::new();

        for record in records {
            match record.data {
                MdnsRecordData::Ptr(instance) => {
                    if !record.name.eq_ignore_ascii_case(SMB_SERVICE_NAME) {
                        continue;
                    }
                    let key = normalize_dns_name(&instance);
                    let service = services.entry(key.clone()).or_insert_with(|| SmbService {
                        instance_name: instance.clone(),
                        source_addr: Some(addr.ip()),
                        ..Default::default()
                    });
                    if service.source_addr.is_none() {
                        service.source_addr = Some(addr.ip());
                    }
                    if queried_services.insert(key) {
                        service_queries.push((instance, DNS_TYPE_SRV));
                        service_queries.push((service.instance_name.clone(), DNS_TYPE_TXT));
                    }
                }
                MdnsRecordData::Srv { port, target } => {
                    let key = normalize_dns_name(&record.name);
                    let service = services.entry(key).or_insert_with(|| SmbService {
                        instance_name: record.name.clone(),
                        source_addr: Some(addr.ip()),
                        ..Default::default()
                    });
                    service.port = Some(port);
                    service.target = Some(target.clone());
                    if queried_hosts.insert(normalize_dns_name(&target)) {
                        host_queries.push((target.clone(), DNS_TYPE_A));
                        host_queries.push((target, DNS_TYPE_AAAA));
                    }
                }
                MdnsRecordData::Txt(items) => {
                    let key = normalize_dns_name(&record.name);
                    let service = services.entry(key).or_insert_with(|| SmbService {
                        instance_name: record.name.clone(),
                        source_addr: Some(addr.ip()),
                        ..Default::default()
                    });
                    service.txt = items;
                }
                MdnsRecordData::A(address) => {
                    let hostname = normalize_dns_name(&record.name);
                    for service in services.values_mut() {
                        if service
                            .target
                            .as_ref()
                            .map(|target| normalize_dns_name(target) == hostname)
                            .unwrap_or(false)
                            && !service.addresses.contains(&IpAddr::V4(address))
                        {
                            service.addresses.push(IpAddr::V4(address));
                        }
                    }
                }
                MdnsRecordData::Aaaa | MdnsRecordData::Other => {}
            }
        }

        if !service_queries.is_empty() {
            let queries = service_queries
                .iter()
                .map(|(name, record_type)| (name.as_str(), *record_type))
                .collect::<Vec<_>>();
            let Ok(query) = time::timeout_at(
                deadline,
                send_query(&socket, target, &queries, !receives_multicast),
            )
            .await else {
                break;
            };
            query?;
        }
        if !host_queries.is_empty() {
            let queries = host_queries
                .iter()
                .filter(|(name, _)| !name.is_empty())
                .map(|(name, record_type)| (name.as_str(), *record_type))
                .collect::<Vec<_>>();
            if !queries.is_empty() {
                let Ok(query) = time::timeout_at(
                    deadline,
                    send_query(&socket, target, &queries, !receives_multicast),
                )
                .await else {
                    break;
                };
                query?;
            }
        }

        for service in services.values() {
            let Some(device) = service_to_device(service.clone()) else {
                continue;
            };
            if emitted_locations.insert(device.location.clone()) {
                log::info!(
                    "SMB mDNS device discovered: name={}, location={}, friendly_name={}, server={}",
                    device.instance_name,
                    device.location,
                    device.friendly_name.as_deref().unwrap_or(""),
                    device.server.as_deref().unwrap_or("")
                );
                on_device(device);
            }
        }
    }

    let mut devices = services
        .into_values()
        .filter_map(service_to_device)
        .collect::<Vec<_>>();
    devices.sort_by(|a, b| {
        a.friendly_name
            .as_deref()
            .unwrap_or(&a.instance_name)
            .cmp(b.friendly_name.as_deref().unwrap_or(&b.instance_name))
    });
    for device in &devices {
        log::info!(
            "SMB mDNS device discovered: name={}, location={}, friendly_name={}, server={}",
            device.instance_name,
            device.location,
            device.friendly_name.as_deref().unwrap_or(""),
            device.server.as_deref().unwrap_or("")
        );
    }
    log::info!(
        "SMB mDNS scan finished: discovered={}, packets={}",
        devices.len(),
        packets
    );
    Ok(devices)
}

pub async fn list_directory(
    connection: &NetworkConnectionRecord,
    path: &str,
) -> Result<SmbBrowseResult, String> {
    let connection = parse_smb_connection(connection)?;
    let normalized_path = validate_safe_smb_relative_path(path)?;
    let target = resolve_smb_target(&connection, &normalized_path)?;

    tauri::async_runtime::spawn_blocking(move || browse_directory_blocking(connection, target))
        .await
        .map_err(|e| format!("SMB browse task failed: {}", e))?
}

pub fn build_playback_url(
    connection: &NetworkConnectionRecord,
    file_path: &str,
) -> Result<String, String> {
    let connection = parse_smb_connection(connection)?;
    let normalized_path = validate_safe_smb_relative_path(file_path)?;
    let target = resolve_smb_target(&connection, &normalized_path)?;
    if target.share.is_empty() {
        return Err("SMB share is required for playback".into());
    }
    let path = encode_smb_path(&target.target_path);
    let share = encode_smb_segment(&target.share);
    let suffix = if path.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", path)
    };
    Ok(format!(
        "smb://{}/{}{}",
        connection.server, share, suffix
    ))
}

pub(crate) fn playback_url_with_credentials(
    playback_url: &str,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let username = username.trim();
    if username.is_empty() {
        return Ok(playback_url.to_string());
    }
    let rest = playback_url
        .strip_prefix("smb://")
        .ok_or_else(|| "SMB playback URL must start with smb://".to_string())?;
    let (authority, suffix) = rest
        .split_once('/')
        .map(|(authority, suffix)| (authority, format!("/{suffix}")))
        .unwrap_or((rest, "/".to_string()));
    let authority = authority.rsplit_once('@').map(|(_, value)| value).unwrap_or(authority);
    let (domain, username) = username
        .split_once(';')
        .map(|(domain, user)| (domain.trim(), user.trim()))
        .unwrap_or(("", username));
    let domain = if domain.is_empty() {
        String::new()
    } else {
        format!("{};", encode_smb_userinfo(domain))
    };
    Ok(format!(
        "smb://{}{}:{}@{}{}",
        domain,
        encode_smb_userinfo(username),
        encode_smb_userinfo(password),
        authority,
        suffix
    ))
}

pub struct SmbReadRangeResult {
    pub data: Vec<u8>,
}

pub struct SmbPlaybackFile {
    inner: PlatformPlaybackFile,
    file_size: Option<u64>,
    max_read_size: Option<u32>,
}

unsafe impl Send for SmbPlaybackFile {}

impl SmbPlaybackFile {
    pub fn file_size(&self) -> Option<u64> {
        self.file_size
    }

    pub fn max_read_size(&self) -> Option<u32> {
        self.max_read_size
    }

    pub fn read_range(&mut self, offset: u64, length: usize) -> Result<SmbReadRangeResult, String> {
        let data = self.inner.read_range(offset, length)?;
        Ok(SmbReadRangeResult { data })
    }

    pub fn read_pipeline(
        &mut self,
        requests: &[(u64, u32)],
    ) -> Result<SmbReadRangeResult, String> {
        if requests.is_empty() {
            return Ok(SmbReadRangeResult { data: Vec::new() });
        }

        // Coalesce contiguous chunk requests into single larger SMB reads for better throughput.
        let mut coalesced: Vec<(u64, usize)> = Vec::new();
        for &(offset, length) in requests {
            let len = length as usize;
            if len == 0 {
                continue;
            }
            if let Some(last) = coalesced.last_mut() {
                if last.0.saturating_add(last.1 as u64) == offset {
                    last.1 = last.1.saturating_add(len);
                    continue;
                }
            }
            coalesced.push((offset, len));
        }

        if coalesced.len() == 1 {
            let (offset, len) = coalesced[0];
            return self.read_range(offset, len);
        }

        let total_capacity: usize = coalesced.iter().map(|(_, len)| *len).sum();
        let mut combined = Vec::with_capacity(total_capacity);
        for (offset, len) in coalesced {
            let chunk = self.inner.read_range(offset, len)?;
            let read_len = chunk.len();
            combined.extend_from_slice(&chunk);
            if read_len < len {
                break;
            }
        }
        Ok(SmbReadRangeResult { data: combined })
    }
}

pub async fn open_playback_url(playback_url: String) -> Result<SmbPlaybackFile, String> {
    tauri::async_runtime::spawn_blocking(move || open_playback_url_blocking(&playback_url))
        .await
        .map_err(|e| format!("SMB open task failed: {}", e))?
}

fn open_playback_url_blocking(playback_url: &str) -> Result<SmbPlaybackFile, String> {
    platform::open_playback_url_blocking(playback_url)
}

fn browse_directory_blocking(
    connection: ParsedSmbConnection,
    target: ResolvedSmbTarget,
) -> Result<SmbBrowseResult, String> {
    let mut entries = platform::browse_directory_blocking(&connection, &target)?;
    entries.sort_by(|left, right| match (left.is_dir, right.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
    });

    Ok(SmbBrowseResult {
        path: target.display_path,
        entries,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SmbCredentials {
    domain: String,
    username: String,
    password: String,
}

fn parse_credentials_from_smb_url(playback_url: &str) -> Result<(String, SmbCredentials), String> {
    let url = Url::parse(playback_url.trim())
        .map_err(|e| format!("Invalid SMB playback URL: {e}"))?;
    if url.scheme() != "smb" {
        return Err("SMB playback URL must start with smb://".into());
    }

    let raw_user = percent_decode_str(url.username()).decode_utf8_lossy().to_string();
    let password = url
        .password()
        .map(|value| percent_decode_str(value).decode_utf8_lossy().to_string())
        .unwrap_or_default();
    let (domain, username) = raw_user
        .split_once(';')
        .map(|(domain, user)| (domain.trim().to_string(), user.trim().to_string()))
        .unwrap_or_else(|| (String::new(), raw_user.trim().to_string()));

    let mut clean_url = url.clone();
    let _ = clean_url.set_username("");
    let _ = clean_url.set_password(None);

    Ok((
        clean_url.to_string(),
        SmbCredentials {
            domain,
            username,
            password,
        },
    ))
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_int, c_uint, c_void};
    use std::sync::{Mutex, OnceLock};

    const SMBC_FILE_SHARE: c_uint = 3;
    const SMBC_DIR: c_uint = 7;
    const SMBC_FILE: c_uint = 8;
    const SMBC_LINK: c_uint = 9;
    const DEFAULT_SMB_READ_CHUNK: u32 = 1024 * 1024;

    #[repr(C)]
    struct SmbcCtx {
        _private: [u8; 0],
    }

    #[repr(C)]
    struct SmbcFile {
        _private: [u8; 0],
    }

    #[repr(C)]
    struct SmbcDirent {
        smbc_type: c_uint,
        commentlen: c_uint,
        namelen: c_uint,
        comment: *mut c_char,
        name: [c_char; 1],
    }

    type SmbcAuthDataWithContextFn = unsafe extern "C" fn(
        ctx: *mut SmbcCtx,
        srv: *const c_char,
        shr: *const c_char,
        wg: *mut c_char,
        wglen: c_int,
        un: *mut c_char,
        unlen: c_int,
        pw: *mut c_char,
        pwlen: c_int,
    );

    type SmbcNewContextFn = unsafe extern "C" fn() -> *mut SmbcCtx;
    type SmbcInitContextFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> *mut SmbcCtx;
    type SmbcFreeContextFn = unsafe extern "C" fn(ctx: *mut SmbcCtx, shutdown_ctx: c_int) -> c_int;
    type SmbcSetOptionUserDataFn = unsafe extern "C" fn(ctx: *mut SmbcCtx, user_data: *mut c_void);
    type SmbcGetOptionUserDataFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> *mut c_void;
    type SmbcSetFunctionAuthDataWithContextFn =
        unsafe extern "C" fn(ctx: *mut SmbcCtx, func: SmbcAuthDataWithContextFn);

    type SmbcOpendirFn = unsafe extern "C" fn(ctx: *mut SmbcCtx, fname: *const c_char) -> *mut SmbcFile;
    type SmbcReaddirFn = unsafe extern "C" fn(ctx: *mut SmbcCtx, dir: *mut SmbcFile) -> *mut SmbcDirent;
    type SmbcClosedirFn = unsafe extern "C" fn(ctx: *mut SmbcCtx, dir: *mut SmbcFile) -> c_int;
    type SmbcStatFn =
        unsafe extern "C" fn(ctx: *mut SmbcCtx, fname: *const c_char, st: *mut libc::stat) -> c_int;
    type SmbcOpenFn =
        unsafe extern "C" fn(ctx: *mut SmbcCtx, fname: *const c_char, flags: c_int, mode: libc::mode_t) -> *mut SmbcFile;
    type SmbcReadFn = unsafe extern "C" fn(
        ctx: *mut SmbcCtx,
        file: *mut SmbcFile,
        buf: *mut c_void,
        count: usize,
    ) -> isize;
    type SmbcLseekFn = unsafe extern "C" fn(
        ctx: *mut SmbcCtx,
        file: *mut SmbcFile,
        offset: libc::off_t,
        whence: c_int,
    ) -> libc::off_t;
    type SmbcFstatFn =
        unsafe extern "C" fn(ctx: *mut SmbcCtx, file: *mut SmbcFile, st: *mut libc::stat) -> c_int;
    type SmbcCloseFn = unsafe extern "C" fn(ctx: *mut SmbcCtx, file: *mut SmbcFile) -> c_int;

    type GetOpendirFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcOpendirFn>;
    type GetReaddirFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcReaddirFn>;
    type GetClosedirFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcClosedirFn>;
    type GetStatFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcStatFn>;
    type GetOpenFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcOpenFn>;
    type GetReadFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcReadFn>;
    type GetLseekFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcLseekFn>;
    type GetFstatFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcFstatFn>;
    type GetCloseFn = unsafe extern "C" fn(ctx: *mut SmbcCtx) -> Option<SmbcCloseFn>;

    struct SmbClientApi {
        _handle: usize,
        smbc_new_context: SmbcNewContextFn,
        smbc_init_context: SmbcInitContextFn,
        smbc_free_context: SmbcFreeContextFn,
        smbc_set_option_user_data: SmbcSetOptionUserDataFn,
        smbc_get_option_user_data: SmbcGetOptionUserDataFn,
        smbc_set_function_auth_data_with_context: SmbcSetFunctionAuthDataWithContextFn,
        smbc_get_function_opendir: GetOpendirFn,
        smbc_get_function_readdir: GetReaddirFn,
        smbc_get_function_closedir: GetClosedirFn,
        smbc_get_function_stat: GetStatFn,
        smbc_get_function_open: GetOpenFn,
        smbc_get_function_read: GetReadFn,
        smbc_get_function_lseek: GetLseekFn,
        smbc_get_function_fstat: GetFstatFn,
        smbc_get_function_close: GetCloseFn,
    }

    unsafe fn load_sym<T>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
        let ptr = libc::dlsym(handle, name.as_ptr());
        if ptr.is_null() {
            return Err(format!(
                "Missing symbol {} in libsmbclient",
                name.to_string_lossy()
            ));
        }
        Ok(std::mem::transmute_copy(&ptr))
    }

    fn smb_library_candidates() -> &'static [&'static str] {
        #[cfg(target_os = "macos")]
        {
            &[
                "libsmbclient.dylib",
                "/opt/homebrew/lib/libsmbclient.dylib",
                "/usr/local/lib/libsmbclient.dylib",
            ]
        }
        #[cfg(not(target_os = "macos"))]
        {
            &["libsmbclient.so.0", "libsmbclient.so"]
        }
    }

    fn smb_api() -> Result<&'static SmbClientApi, String> {
        static API: OnceLock<Result<SmbClientApi, String>> = OnceLock::new();
        let res = API.get_or_init(|| unsafe {
            let mut handle = std::ptr::null_mut();
            for candidate in smb_library_candidates() {
                let Ok(c_name) = CString::new(*candidate) else {
                    continue;
                };
                let opened = libc::dlopen(c_name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
                if !opened.is_null() {
                    handle = opened;
                    break;
                }
            }
            if handle.is_null() {
                return Err(
                    "libsmbclient is not installed on this system; install Samba/smbclient to use SMB sources"
                        .to_string(),
                );
            }

            Ok(SmbClientApi {
                _handle: handle as usize,
                smbc_new_context: load_sym(handle, c"smbc_new_context")?,
                smbc_init_context: load_sym(handle, c"smbc_init_context")?,
                smbc_free_context: load_sym(handle, c"smbc_free_context")?,
                smbc_set_option_user_data: load_sym(handle, c"smbc_setOptionUserData")?,
                smbc_get_option_user_data: load_sym(handle, c"smbc_getOptionUserData")?,
                smbc_set_function_auth_data_with_context: load_sym(
                    handle,
                    c"smbc_setFunctionAuthDataWithContext",
                )?,
                smbc_get_function_opendir: load_sym(handle, c"smbc_getFunctionOpendir")?,
                smbc_get_function_readdir: load_sym(handle, c"smbc_getFunctionReaddir")?,
                smbc_get_function_closedir: load_sym(handle, c"smbc_getFunctionClosedir")?,
                smbc_get_function_stat: load_sym(handle, c"smbc_getFunctionStat")?,
                smbc_get_function_open: load_sym(handle, c"smbc_getFunctionOpen")?,
                smbc_get_function_read: load_sym(handle, c"smbc_getFunctionRead")?,
                smbc_get_function_lseek: load_sym(handle, c"smbc_getFunctionLseek")?,
                smbc_get_function_fstat: load_sym(handle, c"smbc_getFunctionFstat")?,
                smbc_get_function_close: load_sym(handle, c"smbc_getFunctionClose")?,
            })
        });
        res.as_ref().map_err(Clone::clone)
    }

    fn context_lifecycle_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    unsafe fn write_c_buf(dst: *mut c_char, max_len: c_int, value: &str) {
        if dst.is_null() || max_len <= 0 {
            return;
        }
        let max_bytes = (max_len as usize).saturating_sub(1);
        let bytes = value.as_bytes();
        let copy_len = bytes.len().min(max_bytes);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst as *mut u8, copy_len);
        *dst.add(copy_len) = 0;
    }

    unsafe extern "C" fn auth_data_with_context_cb(
        ctx: *mut SmbcCtx,
        _srv: *const c_char,
        _shr: *const c_char,
        wg: *mut c_char,
        wglen: c_int,
        un: *mut c_char,
        unlen: c_int,
        pw: *mut c_char,
        pwlen: c_int,
    ) {
        let Ok(api) = smb_api() else {
            return;
        };
        let ptr = (api.smbc_get_option_user_data)(ctx) as *const SmbCredentials;
        if ptr.is_null() {
            return;
        }
        let creds = &*ptr;
        if !creds.domain.is_empty() {
            write_c_buf(wg, wglen, &creds.domain);
        }
        if !creds.username.is_empty() {
            write_c_buf(un, unlen, &creds.username);
        }
        if !creds.password.is_empty() {
            write_c_buf(pw, pwlen, &creds.password);
        }
    }

    struct OwnedSmbCtx {
        api: &'static SmbClientApi,
        ctx: *mut SmbcCtx,
        _creds: Box<SmbCredentials>,
    }

    impl OwnedSmbCtx {
        fn new(creds: SmbCredentials) -> Result<Self, String> {
            let api = smb_api()?;
            let _guard = context_lifecycle_lock().lock().map_err(|e| e.to_string())?;
            let creds_box = Box::new(creds);
            let ctx = unsafe { (api.smbc_new_context)() };
            if ctx.is_null() {
                return Err("Failed to allocate libsmbclient context".to_string());
            }
            unsafe {
                (api.smbc_set_option_user_data)(
                    ctx,
                    &*creds_box as *const SmbCredentials as *mut c_void,
                );
                (api.smbc_set_function_auth_data_with_context)(ctx, auth_data_with_context_cb);
                let inited = (api.smbc_init_context)(ctx);
                if inited.is_null() {
                    (api.smbc_free_context)(ctx, 1);
                    return Err("Failed to initialize libsmbclient context".to_string());
                }
            }
            Ok(Self {
                api,
                ctx,
                _creds: creds_box,
            })
        }
    }

    impl Drop for OwnedSmbCtx {
        fn drop(&mut self) {
            if !self.ctx.is_null() {
                let _guard = context_lifecycle_lock().lock();
                unsafe {
                    (self.api.smbc_free_context)(self.ctx, 1);
                }
                self.ctx = std::ptr::null_mut();
            }
        }
    }

    pub struct PlatformPlaybackFile {
        ctx: OwnedSmbCtx,
        file: *mut SmbcFile,
    }

    impl PlatformPlaybackFile {
        pub fn read_range(&mut self, offset: u64, length: usize) -> Result<Vec<u8>, String> {
            if self.file.is_null() {
                return Err("SMB file is closed".to_string());
            }
            if length == 0 {
                return Ok(Vec::new());
            }
            let lseek_fn = unsafe { (self.ctx.api.smbc_get_function_lseek)(self.ctx.ctx) }
                .ok_or_else(|| "libsmbclient lseek function unavailable".to_string())?;
            let read_fn = unsafe { (self.ctx.api.smbc_get_function_read)(self.ctx.ctx) }
                .ok_or_else(|| "libsmbclient read function unavailable".to_string())?;

            let off = libc::off_t::try_from(offset)
                .map_err(|_| "SMB offset overflow".to_string())?;
            let seeked = unsafe { lseek_fn(self.ctx.ctx, self.file, off, libc::SEEK_SET) };
            if seeked < 0 {
                return Err(format!("SMB seek failed: {}", std::io::Error::last_os_error()));
            }

            let mut out = vec![0u8; length];
            let mut total_read = 0usize;
            while total_read < length {
                let n = unsafe {
                    read_fn(
                        self.ctx.ctx,
                        self.file,
                        out[total_read..].as_mut_ptr() as *mut c_void,
                        length - total_read,
                    )
                };
                if n < 0 {
                    return Err(format!("SMB read failed: {}", std::io::Error::last_os_error()));
                }
                if n == 0 {
                    break;
                }
                total_read += n as usize;
            }
            out.truncate(total_read);
            Ok(out)
        }
    }

    impl Drop for PlatformPlaybackFile {
        fn drop(&mut self) {
            if !self.file.is_null() {
                if let Some(close_fn) = unsafe { (self.ctx.api.smbc_get_function_close)(self.ctx.ctx) }
                {
                    unsafe {
                        close_fn(self.ctx.ctx, self.file);
                    }
                }
                self.file = std::ptr::null_mut();
            }
        }
    }

    pub(super) fn open_playback_url_blocking(playback_url: &str) -> Result<SmbPlaybackFile, String> {
        let (clean_url, creds) = parse_credentials_from_smb_url(playback_url)?;
        let owned_ctx = OwnedSmbCtx::new(creds)?;
        let c_uri = CString::new(clean_url)
            .map_err(|_| "SMB URI contains an embedded NUL byte".to_string())?;

        let open_fn = unsafe { (owned_ctx.api.smbc_get_function_open)(owned_ctx.ctx) }
            .ok_or_else(|| "libsmbclient open function unavailable".to_string())?;
        let file = unsafe { open_fn(owned_ctx.ctx, c_uri.as_ptr(), libc::O_RDONLY, 0) };
        if file.is_null() {
            return Err(format!("SMB open failed: {}", std::io::Error::last_os_error()));
        }

        let mut file_size = None;
        if let Some(fstat_fn) = unsafe { (owned_ctx.api.smbc_get_function_fstat)(owned_ctx.ctx) } {
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if unsafe { fstat_fn(owned_ctx.ctx, file, &mut st) } == 0 && st.st_size >= 0 {
                file_size = Some(st.st_size as u64);
            }
        }

        Ok(SmbPlaybackFile {
            inner: PlatformPlaybackFile {
                ctx: owned_ctx,
                file,
            },
            file_size,
            max_read_size: Some(DEFAULT_SMB_READ_CHUNK),
        })
    }

    pub(super) fn browse_directory_blocking(
        connection: &ParsedSmbConnection,
        target: &ResolvedSmbTarget,
    ) -> Result<Vec<SmbBrowseEntry>, String> {
        let creds = SmbCredentials {
            domain: connection.domain.clone(),
            username: connection.username.clone(),
            password: connection.password.clone(),
        };
        let owned_ctx = OwnedSmbCtx::new(creds)?;

        let dir_url = build_browse_url(&connection.server, &target.share, &target.target_path);
        let c_dir_url = CString::new(dir_url.clone())
            .map_err(|_| "SMB directory URL contains an embedded NUL byte".to_string())?;

        let opendir_fn = unsafe { (owned_ctx.api.smbc_get_function_opendir)(owned_ctx.ctx) }
            .ok_or_else(|| "libsmbclient opendir function unavailable".to_string())?;
        let readdir_fn = unsafe { (owned_ctx.api.smbc_get_function_readdir)(owned_ctx.ctx) }
            .ok_or_else(|| "libsmbclient readdir function unavailable".to_string())?;
        let closedir_fn = unsafe { (owned_ctx.api.smbc_get_function_closedir)(owned_ctx.ctx) }
            .ok_or_else(|| "libsmbclient closedir function unavailable".to_string())?;
        let stat_fn = unsafe { (owned_ctx.api.smbc_get_function_stat)(owned_ctx.ctx) };

        let dir = unsafe { opendir_fn(owned_ctx.ctx, c_dir_url.as_ptr()) };
        if dir.is_null() {
            return Err(format!("SMB browse failed: {}", std::io::Error::last_os_error()));
        }

        let mut entries = Vec::new();
        loop {
            let dirent = unsafe { readdir_fn(owned_ctx.ctx, dir) };
            if dirent.is_null() {
                break;
            }
            let dirent_ref = unsafe { &*dirent };
            let name = unsafe { CStr::from_ptr(dirent_ref.name.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_string();
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let is_share_root = target.share.is_empty();
            if is_share_root && name.eq_ignore_ascii_case("IPC$") {
                continue;
            }

            let is_dir = match dirent_ref.smbc_type {
                SMBC_DIR | SMBC_FILE_SHARE => true,
                SMBC_FILE | SMBC_LINK => false,
                _ => continue,
            };

            let mut size = None;
            let mut modified_at = None;
            if !is_share_root {
                if let Some(stat_call) = stat_fn {
                    let child_url = format!(
                        "{}/{}",
                        dir_url.trim_end_matches('/'),
                        encode_smb_segment(&name)
                    );
                    if let Ok(c_child) = CString::new(child_url) {
                        let mut st: libc::stat = unsafe { std::mem::zeroed() };
                        if unsafe { stat_call(owned_ctx.ctx, c_child.as_ptr(), &mut st) } == 0 {
                            if !is_dir && st.st_size >= 0 {
                                size = Some(st.st_size as u64);
                            }
                            if st.st_mtime > 0 {
                                modified_at = DateTime::<Utc>::from_timestamp(st.st_mtime as i64, 0)
                                    .map(|dt| dt.to_rfc3339());
                            }
                        }
                    }
                }
            }

            let entry_path = child_path(&target.display_path, &name);
            entries.push(SmbBrowseEntry {
                name,
                path: entry_path,
                is_dir,
                size,
                modified_at,
            });
        }

        unsafe {
            closedir_fn(owned_ctx.ctx, dir);
        }

        Ok(entries)
    }

    fn build_browse_url(server: &str, share: &str, target_path: &str) -> String {
        if share.is_empty() {
            return format!("smb://{server}");
        }
        let encoded_share = encode_smb_segment(share);
        let encoded_path = encode_smb_path(target_path);
        if encoded_path.is_empty() {
            format!("smb://{server}/{encoded_share}")
        } else {
            format!("smb://{server}/{encoded_share}/{encoded_path}")
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::fs::{self, File};
    use std::io::{Read, Seek, SeekFrom};
    use std::path::PathBuf;
    use std::time::UNIX_EPOCH;
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_ASSIGNED, ERROR_SESSION_CREDENTIAL_CONFLICT, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::WNet::{
        WNetAddConnection2W, NETRESOURCEW, RESOURCETYPE_DISK,
    };

    pub struct PlatformPlaybackFile {
        file: File,
    }

    impl PlatformPlaybackFile {
        pub fn read_range(&mut self, offset: u64, length: usize) -> Result<Vec<u8>, String> {
            if length == 0 {
                return Ok(Vec::new());
            }
            self.file
                .seek(SeekFrom::Start(offset))
                .map_err(|e| format!("SMB seek failed: {e}"))?;
            let mut buf = vec![0u8; length];
            let mut total = 0usize;
            while total < length {
                let n = self
                    .file
                    .read(&mut buf[total..])
                    .map_err(|e| format!("SMB read failed: {e}"))?;
                if n == 0 {
                    break;
                }
                total += n;
            }
            buf.truncate(total);
            Ok(buf)
        }
    }

    fn to_wide_null(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn connect_unc_share(unc_share: &str, creds: &SmbCredentials) -> Result<(), String> {
        let remote_w = to_wide_null(unc_share);
        let full_user = if creds.username.is_empty() {
            None
        } else if creds.domain.is_empty() {
            Some(creds.username.clone())
        } else {
            Some(format!("{}\\{}", creds.domain, creds.username))
        };
        let user_w = full_user.as_deref().map(to_wide_null);
        let pass_w = (!creds.username.is_empty()).then(|| to_wide_null(&creds.password));

        let net_res = NETRESOURCEW {
            dwScope: 0,
            dwType: RESOURCETYPE_DISK,
            dwDisplayType: 0,
            dwUsage: 0,
            lpLocalName: std::ptr::null_mut(),
            lpRemoteName: remote_w.as_ptr() as *mut u16,
            lpComment: std::ptr::null_mut(),
            lpProvider: std::ptr::null_mut(),
        };

        let status = unsafe {
            WNetAddConnection2W(
                &net_res,
                pass_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                user_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                0,
            )
        };

        if status == NO_ERROR
            || status == ERROR_ALREADY_ASSIGNED
            || status == ERROR_SESSION_CREDENTIAL_CONFLICT
        {
            Ok(())
        } else {
            Err(format!("Windows SMB connection failed (Win32 error {status})"))
        }
    }

    pub(super) fn smb_url_to_unc_parts(playback_url: &str) -> Result<(String, PathBuf), String> {
        let url = Url::parse(playback_url.trim())
            .map_err(|e| format!("Invalid SMB URL: {e}"))?;
        let host = url
            .host_str()
            .ok_or_else(|| "SMB URL host is required".to_string())?;
        let segments: Vec<String> = url
            .path_segments()
            .map(|segs| {
                segs.filter(|s| !s.is_empty())
                    .map(|s| percent_decode_str(s).decode_utf8_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let share = segments
            .first()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "SMB share is required".to_string())?;
        let unc_share = format!(r"\\{}\{}", host, share);
        let mut full_path = PathBuf::from(&unc_share);
        for seg in segments.iter().skip(1) {
            full_path.push(seg);
        }
        Ok((unc_share, full_path))
    }

    pub(super) fn open_playback_url_blocking(playback_url: &str) -> Result<SmbPlaybackFile, String> {
        let (clean_url, creds) = parse_credentials_from_smb_url(playback_url)?;
        let (unc_share, full_path) = smb_url_to_unc_parts(&clean_url)?;
        connect_unc_share(&unc_share, &creds)?;
        let file = File::open(&full_path)
            .map_err(|e| format!("Failed to open SMB file {}: {e}", full_path.display()))?;
        let file_size = file.metadata().ok().map(|meta| meta.len());
        Ok(SmbPlaybackFile {
            inner: PlatformPlaybackFile { file },
            file_size,
            max_read_size: Some(1024 * 1024),
        })
    }

    pub(super) fn browse_directory_blocking(
        connection: &ParsedSmbConnection,
        target: &ResolvedSmbTarget,
    ) -> Result<Vec<SmbBrowseEntry>, String> {
        if target.share.is_empty() {
            return Err("On Windows, configure an SMB URL including the share name (smb://host/share)".to_string());
        }
        let host = connection
            .server
            .split(':')
            .next()
            .unwrap_or(&connection.server);
        let unc_share = format!(r"\\{}\{}", host, target.share);
        connect_unc_share(
            &unc_share,
            &SmbCredentials {
                domain: connection.domain.clone(),
                username: connection.username.clone(),
                password: connection.password.clone(),
            },
        )?;

        let mut dir_path = PathBuf::from(&unc_share);
        for seg in target
            .target_path
            .trim_start_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
        {
            dir_path.push(seg);
        }

        let read_dir = fs::read_dir(&dir_path)
            .map_err(|e| format!("Failed to read SMB directory {}: {e}", dir_path.display()))?;
        let mut entries = Vec::new();
        for item in read_dir.flatten() {
            let name = item.file_name().to_string_lossy().to_string();
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let meta = item.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = if is_dir {
                None
            } else {
                meta.as_ref().map(|m| m.len())
            };
            let modified_at = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .and_then(|d| DateTime::<Utc>::from_timestamp(d.as_secs() as i64, 0))
                .map(|dt| dt.to_rfc3339());
            let entry_path = child_path(&target.display_path, &name);
            entries.push(SmbBrowseEntry {
                name,
                path: entry_path,
                is_dir,
                size,
                modified_at,
            });
        }
        Ok(entries)
    }
}

#[cfg(not(any(unix, windows)))]
mod platform {
    use super::*;

    pub struct PlatformPlaybackFile;

    impl PlatformPlaybackFile {
        pub fn read_range(&mut self, _offset: u64, _length: usize) -> Result<Vec<u8>, String> {
            Err("SMB protocol is not supported on this platform".to_string())
        }
    }

    pub(super) fn open_playback_url_blocking(_playback_url: &str) -> Result<SmbPlaybackFile, String> {
        Err("SMB protocol is not supported on this platform".to_string())
    }

    pub(super) fn browse_directory_blocking(
        _connection: &ParsedSmbConnection,
        _target: &ResolvedSmbTarget,
    ) -> Result<Vec<SmbBrowseEntry>, String> {
        Err("SMB protocol is not supported on this platform".to_string())
    }
}

use platform::PlatformPlaybackFile;

fn parse_smb_connection(
    connection: &NetworkConnectionRecord,
) -> Result<ParsedSmbConnection, String> {
    // Reject traversal in the raw URL: `Url::parse` collapses `..` segments
    // before the parsed path can be inspected, which would hide them.
    let raw_url = connection.base_url.trim();
    let raw_path = raw_url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(raw_url)
        .split_once('/')
        .map(|(_, path)| path)
        .unwrap_or("");
    if raw_path
        .split(['/', '?', '#'])
        .filter(|segment| !segment.is_empty())
        .any(|segment| {
            let decoded = percent_decode_str(segment).decode_utf8_lossy();
            decoded == "." || decoded == ".."
        })
    {
        return Err("SMB URL contains an invalid path segment".into());
    }

    let url = Url::parse(connection.base_url.trim())
        .map_err(|e| format!("Invalid SMB URL: {}", e))?;
    if url.scheme() != "smb" {
        return Err("SMB URL must start with smb://".into());
    }

    let mut server = url
        .host_str()
        .ok_or_else(|| "SMB URL host is required".to_string())?
        .to_string();
    if let Some(port) = url.port() {
        server = format!("{}:{}", server, port);
    }

    let segments = url
        .path_segments()
        .map(|segments| {
            segments
                .filter(|segment| !segment.is_empty())
                .map(|segment| percent_decode_str(segment).decode_utf8_lossy().to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if segments
        .iter()
        .any(|segment| segment == "." || segment == ".." || segment.contains('\\') || segment.contains('\0'))
    {
        return Err("SMB URL contains an invalid path segment".into());
    }
    let share = segments
        .first()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let root_path = if share.is_some() && segments.len() > 1 {
        normalize_path(&format!("/{}", segments[1..].join("/")))
    } else {
        "/".to_string()
    };

    let mut username = connection.username.trim().to_string();
    let mut password = connection.password.clone();
    if username.is_empty() && !url.username().is_empty() {
        username = percent_decode_str(url.username()).decode_utf8_lossy().to_string();
    }
    if password.is_empty() {
        if let Some(url_password) = url.password() {
            password = percent_decode_str(url_password).decode_utf8_lossy().to_string();
        }
    }
    let mut domain = String::new();
    if let Some((domain_part, user_part)) = username.split_once(';') {
        domain = domain_part.trim().to_string();
        username = user_part.trim().to_string();
    }

    Ok(ParsedSmbConnection {
        server,
        share,
        root_path,
        domain,
        username,
        password,
    })
}

fn validate_safe_smb_relative_path(path: &str) -> Result<String, String> {
    if path.contains('\0') || path.contains('\\') {
        return Err("SMB path contains invalid characters".to_string());
    }
    let trimmed = path.trim();
    if trimmed
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return Err("SMB path cannot contain relative traversal segments".to_string());
    }
    Ok(normalize_path(trimmed))
}

fn resolve_smb_target(
    connection: &ParsedSmbConnection,
    path: &str,
) -> Result<ResolvedSmbTarget, String> {
    let normalized_path = validate_safe_smb_relative_path(path)?;
    if let Some(share) = &connection.share {
        let target_path = join_paths(&connection.root_path, &normalized_path);
        let display_path = normalize_path_without_root(&connection.root_path, &target_path);
        return Ok(ResolvedSmbTarget {
            share: share.clone(),
            target_path,
            display_path,
        });
    }

    if normalized_path == "/" {
        return Ok(ResolvedSmbTarget {
            share: String::new(),
            target_path: "/".to_string(),
            display_path: "/".to_string(),
        });
    }

    let mut segments = normalized_path
        .trim_start_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty());
    let share = segments
        .next()
        .map(|segment| segment.to_string())
        .ok_or_else(|| "SMB share is required".to_string())?;
    let remaining = segments.collect::<Vec<_>>();
    let target_path = if remaining.is_empty() {
        "/".to_string()
    } else {
        normalize_path(&format!("/{}", remaining.join("/")))
    };

    Ok(ResolvedSmbTarget {
        share,
        target_path,
        display_path: normalized_path,
    })
}

fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    let with_leading = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{}", trimmed)
    };
    with_leading.trim_end_matches('/').to_string()
}

fn join_paths(root: &str, path: &str) -> String {
    let root = normalize_path(root);
    let path = normalize_path(path);
    if root == "/" {
        return path;
    }
    if path == "/" {
        return root;
    }
    format!("{}/{}", root.trim_end_matches('/'), path.trim_start_matches('/'))
}

fn child_path(parent: &str, name: &str) -> String {
    let parent = normalize_path(parent);
    if parent == "/" {
        format!("/{}", name)
    } else {
        format!("{}/{}", parent, name)
    }
}

fn normalize_path_without_root(root: &str, path: &str) -> String {
    let root = normalize_path(root);
    let path = normalize_path(path);
    if root == "/" {
        return path;
    }
    if path == root {
        return "/".to_string();
    }
    path.strip_prefix(root.trim_end_matches('/'))
        .map(normalize_path)
        .unwrap_or(path)
}

fn encode_smb_segment(value: &str) -> String {
    utf8_percent_encode(value, SMB_PATH_ENCODE_SET).to_string()
}

fn encode_smb_path(path: &str) -> String {
    normalize_path(path)
        .trim_start_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(encode_smb_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_smb_userinfo(value: &str) -> String {
    utf8_percent_encode(value, SMB_USERINFO_ENCODE_SET).to_string()
}

async fn send_query(
    socket: &UdpSocket,
    target: SocketAddr,
    questions: &[(&str, u16)],
    request_unicast_response: bool,
) -> Result<(), String> {
    if questions.is_empty() {
        return Ok(());
    }
    let mut packet = Vec::with_capacity(512);
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&(questions.len() as u16).to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    for (name, record_type) in questions {
        encode_dns_name(name, &mut packet)?;
        packet.extend_from_slice(&record_type.to_be_bytes());
        let record_class = if request_unicast_response {
            DNS_CLASS_IN_QU
        } else {
            DNS_CLASS_IN
        };
        packet.extend_from_slice(&record_class.to_be_bytes());
    }
    socket
        .send_to(&packet, target)
        .await
        .map_err(|e| format!("Failed to send mDNS query: {}", e))?;
    Ok(())
}

async fn create_mdns_socket() -> Result<(UdpSocket, bool), String> {
    match create_multicast_mdns_socket() {
        Ok(socket) => return Ok((socket, true)),
        Err(error) => {
            log::debug!(
                "Failed to bind SMB mDNS multicast listener, falling back to unicast replies: {}",
                error
            );
        }
    }

    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Failed to bind fallback mDNS UDP socket: {}", e))?;
    Ok((socket, false))
}

fn create_multicast_mdns_socket() -> Result<UdpSocket, String> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| format!("Failed to create mDNS socket: {}", e))?;
    socket
        .set_reuse_address(true)
        .map_err(|e| format!("Failed to set mDNS SO_REUSEADDR: {}", e))?;
    #[cfg(unix)]
    socket
        .set_reuse_port(true)
        .map_err(|e| format!("Failed to set mDNS SO_REUSEPORT: {}", e))?;
    socket
        .bind(&SocketAddr::from(([0, 0, 0, 0], 5353)).into())
        .map_err(|e| format!("Failed to bind mDNS multicast port 5353: {}", e))?;
    socket
        .join_multicast_v4(&MDNS_MULTICAST_IPV4, &Ipv4Addr::UNSPECIFIED)
        .map_err(|e| format!("Failed to join mDNS multicast group: {}", e))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to set mDNS socket nonblocking: {}", e))?;

    let std_socket: std::net::UdpSocket = socket.into();
    std_socket
        .set_multicast_loop_v4(true)
        .map_err(|e| format!("Failed to enable mDNS multicast loop: {}", e))?;
    std_socket
        .set_multicast_ttl_v4(255)
        .map_err(|e| format!("Failed to set mDNS multicast TTL: {}", e))?;
    UdpSocket::from_std(std_socket).map_err(|e| format!("Failed to wrap mDNS socket: {}", e))
}

fn parse_mdns_records(packet: &[u8]) -> Result<Vec<MdnsRecord>, String> {
    if packet.len() < 12 {
        return Ok(Vec::new());
    }
    let qdcount = read_u16(packet, 4)? as usize;
    let ancount = read_u16(packet, 6)? as usize;
    let nscount = read_u16(packet, 8)? as usize;
    let arcount = read_u16(packet, 10)? as usize;
    let mut offset = 12usize;

    for _ in 0..qdcount {
        let (_, next) = read_dns_name(packet, offset)?;
        offset = next.saturating_add(4);
        if offset > packet.len() {
            return Ok(Vec::new());
        }
    }

    let mut records = Vec::new();
    for _ in 0..(ancount + nscount + arcount) {
        let (name, next) = read_dns_name(packet, offset)?;
        offset = next;
        if offset + 10 > packet.len() {
            break;
        }
        let record_type = read_u16(packet, offset)?;
        offset += 2;
        let _class = read_u16(packet, offset)?;
        offset += 2;
        let _ttl = read_u32(packet, offset)?;
        offset += 4;
        let data_len = read_u16(packet, offset)? as usize;
        offset += 2;
        if offset + data_len > packet.len() {
            break;
        }
        let data_offset = offset;
        let data_end = offset + data_len;
        offset = data_end;

        let data = match record_type {
            DNS_TYPE_PTR => {
                let (value, _) = read_dns_name(packet, data_offset)?;
                MdnsRecordData::Ptr(value)
            }
            DNS_TYPE_SRV => {
                if data_offset + 6 > data_end {
                    MdnsRecordData::Other
                } else {
                    let port = read_u16(packet, data_offset + 4)?;
                    let (target, _) = read_dns_name(packet, data_offset + 6)?;
                    MdnsRecordData::Srv { port, target }
                }
            }
            DNS_TYPE_TXT => MdnsRecordData::Txt(read_txt_record(&packet[data_offset..data_end])),
            DNS_TYPE_A => {
                if data_len == 4 {
                    MdnsRecordData::A(Ipv4Addr::new(
                        packet[data_offset],
                        packet[data_offset + 1],
                        packet[data_offset + 2],
                        packet[data_offset + 3],
                    ))
                } else {
                    MdnsRecordData::Other
                }
            }
            DNS_TYPE_AAAA => MdnsRecordData::Aaaa,
            _ => MdnsRecordData::Other,
        };
        records.push(MdnsRecord { name, data });
    }

    Ok(records)
}

fn service_to_device(service: SmbService) -> Option<SmbDevice> {
    let host = service
        .addresses
        .iter()
        .find(|addr| matches!(addr, IpAddr::V4(_)))
        .or_else(|| service.addresses.first())
        .map(|addr| addr.to_string())
        .or_else(|| service.target.as_deref().map(trim_trailing_dot))
        .or_else(|| service.source_addr.map(|addr| addr.to_string()))?;
    let port = service.port.unwrap_or(445);
    let location = if port == 445 {
        format!("smb://{}/", host)
    } else {
        format!("smb://{}:{}/", host, port)
    };
    let friendly_name = service_label(&service.instance_name);
    let server = service
        .target
        .as_deref()
        .map(trim_trailing_dot)
        .or_else(|| service.txt.iter().find(|item| !item.is_empty()).cloned());

    Some(SmbDevice {
        instance_name: service.instance_name,
        location,
        friendly_name,
        server,
        service_type: SMB_SERVICE_NAME.to_string(),
    })
}

fn service_label(instance_name: &str) -> Option<String> {
    let lower = instance_name.to_ascii_lowercase();
    let suffix = format!(".{}", SMB_SERVICE_NAME);
    let value = if lower.ends_with(&suffix) {
        &instance_name[..instance_name.len().saturating_sub(suffix.len())]
    } else {
        instance_name
    };
    let label = trim_trailing_dot(value).trim().to_string();
    if label.is_empty() {
        None
    } else {
        Some(label)
    }
}

fn encode_dns_name(name: &str, packet: &mut Vec<u8>) -> Result<(), String> {
    for label in name.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        if bytes.len() > 63 {
            return Err(format!("mDNS label is too long: {}", label));
        }
        packet.push(bytes.len() as u8);
        packet.extend_from_slice(bytes);
    }
    packet.push(0);
    Ok(())
}

fn read_dns_name(packet: &[u8], offset: usize) -> Result<(String, usize), String> {
    let mut labels = Vec::new();
    let mut cursor = offset;
    let mut next_offset = None;
    let mut jumps = 0usize;

    loop {
        if cursor >= packet.len() {
            return Err("Malformed mDNS packet: name exceeds packet".to_string());
        }
        let len = packet[cursor];
        if len & 0xC0 == 0xC0 {
            if cursor + 1 >= packet.len() {
                return Err("Malformed mDNS packet: truncated pointer".to_string());
            }
            let pointer = (((len & 0x3F) as usize) << 8) | packet[cursor + 1] as usize;
            if next_offset.is_none() {
                next_offset = Some(cursor + 2);
            }
            cursor = pointer;
            jumps += 1;
            if jumps > 16 {
                return Err("Malformed mDNS packet: pointer loop".to_string());
            }
            continue;
        }
        if len == 0 {
            let end = next_offset.unwrap_or(cursor + 1);
            return Ok((labels.join("."), end));
        }
        cursor += 1;
        let end = cursor + len as usize;
        if end > packet.len() {
            return Err("Malformed mDNS packet: truncated label".to_string());
        }
        labels.push(String::from_utf8_lossy(&packet[cursor..end]).to_string());
        cursor = end;
    }
}

fn read_txt_record(data: &[u8]) -> Vec<String> {
    let mut offset = 0usize;
    let mut items = Vec::new();
    while offset < data.len() {
        let len = data[offset] as usize;
        offset += 1;
        if offset + len > data.len() {
            break;
        }
        items.push(String::from_utf8_lossy(&data[offset..offset + len]).to_string());
        offset += len;
    }
    items
}

fn normalize_dns_name(value: &str) -> String {
    trim_trailing_dot(value).to_ascii_lowercase()
}

fn trim_trailing_dot(value: &str) -> String {
    value.trim_end_matches('.').to_string()
}

fn read_u16(packet: &[u8], offset: usize) -> Result<u16, String> {
    if offset + 2 > packet.len() {
        return Err("Malformed mDNS packet: expected u16".to_string());
    }
    Ok(u16::from_be_bytes([packet[offset], packet[offset + 1]]))
}

fn read_u32(packet: &[u8], offset: usize) -> Result<u32, String> {
    if offset + 4 > packet.len() {
        return Err("Malformed mDNS packet: expected u32".to_string());
    }
    Ok(u32::from_be_bytes([
        packet[offset],
        packet[offset + 1],
        packet[offset + 2],
        packet[offset + 3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_record(base_url: &str, username: &str, password: &str) -> NetworkConnectionRecord {
        NetworkConnectionRecord {
            id: "conn-1".to_string(),
            label: "NAS".to_string(),
            protocol: "smb".to_string(),
            base_url: base_url.to_string(),
            username: username.to_string(),
            password: password.to_string(),
            default_path: "/".to_string(),
            tls_certificate_der: None,
        }
    }

    #[test]
    fn parses_smb_connection_and_domain_user() {
        let conn = test_record("smb://nas.local/Media/Movies", "WORKGROUP;alice", "secret");
        let parsed = parse_smb_connection(&conn).unwrap();
        assert_eq!(parsed.server, "nas.local");
        assert_eq!(parsed.share.as_deref(), Some("Media"));
        assert_eq!(parsed.root_path, "/Movies");
        assert_eq!(parsed.domain, "WORKGROUP");
        assert_eq!(parsed.username, "alice");
        assert_eq!(parsed.password, "secret");
    }

    #[test]
    fn resolves_target_with_and_without_share_root() {
        let with_share = parse_smb_connection(&test_record("smb://nas.local/Media/Shows", "", "")).unwrap();
        let resolved = resolve_smb_target(&with_share, "/Season 1/ep1.mkv").unwrap();
        assert_eq!(resolved.share, "Media");
        assert_eq!(resolved.target_path, "/Shows/Season 1/ep1.mkv");
        assert_eq!(resolved.display_path, "/Season 1/ep1.mkv");

        let no_share = parse_smb_connection(&test_record("smb://nas.local", "", "")).unwrap();
        let resolved = resolve_smb_target(&no_share, "/Media/ep1.mkv").unwrap();
        assert_eq!(resolved.share, "Media");
        assert_eq!(resolved.target_path, "/ep1.mkv");
        assert_eq!(resolved.display_path, "/Media/ep1.mkv");
    }

    #[test]
    fn builds_playback_url_and_strips_embedded_credentials_cleanly() {
        let conn = test_record("smb://192.168.1.10/Media", "WORKGROUP;user", "p@ss:1");
        let url = build_playback_url(&conn, "/Anime/My Movie [1080p].mkv").unwrap();
        assert_eq!(
            url,
            "smb://192.168.1.10/Media/Anime/My%20Movie%20%5B1080p%5D.mkv"
        );
        let with_creds = playback_url_with_credentials(&url, "WORKGROUP;user", "p@ss:1").unwrap();
        assert!(with_creds.starts_with("smb://WORKGROUP;user:p%40ss%3A1@192.168.1.10/Media/"));

        let (clean, creds) = parse_credentials_from_smb_url(&with_creds).unwrap();
        assert_eq!(clean, url);
        assert_eq!(creds.domain, "WORKGROUP");
        assert_eq!(creds.username, "user");
        assert_eq!(creds.password, "p@ss:1");
    }

    #[test]
    fn rejects_path_traversal_and_backslashes_in_smb_targets() {
        let conn = test_record("smb://192.168.1.10/Media/Shows", "", "");
        assert!(build_playback_url(&conn, "/../../Secrets/secret.mkv").is_err());
        assert!(build_playback_url(&conn, "/Season 1\\ep1.mkv").is_err());
        assert!(build_playback_url(&conn, "/./ep1.mkv").is_err());
        assert!(parse_smb_connection(&test_record("smb://192.168.1.10/Media/../Other", "", "")).is_err());
    }
}
