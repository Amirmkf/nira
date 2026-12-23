use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Mutex;
use std::time::Duration;
use chrono::{DateTime, Utc};
use percent_encoding::{percent_decode_str, percent_encode, utf8_percent_encode, AsciiSet, CONTROLS};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::time::{self, Instant};
use url::Url;

use crate::network::types::DiscoveredSmbAlias;
use crate::store::network_connection_store::NetworkConnectionRecord;

mod netbios;

const MDNS_MULTICAST_ADDR: &str = "224.0.0.251:5353";
const MDNS_MULTICAST_IPV4: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const SMB_SERVICE_NAME: &str = "_smb._tcp.local";
const DNS_TYPE_A: u16 = 1;
const DNS_TYPE_PTR: u16 = 12;
const DNS_TYPE_AAAA: u16 = 28;
const DNS_TYPE_SRV: u16 = 33;
const DNS_CLASS_IN: u16 = 0x0001;
const DNS_CLASS_IN_QU: u16 = 0x8001;
const DNS_CACHE_FLUSH: u16 = 0x8000;
const MDNS_CACHE_FLUSH_GRACE: Duration = Duration::from_secs(1);
const MDNS_GOODBYE_GRACE: Duration = Duration::from_secs(1);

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
    .add(b'=')
    .add(b'@');

#[derive(Clone)]
pub struct SmbDevice {
    pub instance_name: String,
    pub location: String,
    pub friendly_name: Option<String>,
    pub server: Option<String>,
    pub service_type: String,
    pub(crate) smb_aliases: Vec<DiscoveredSmbAlias>,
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

#[derive(Default)]
struct SmbService {
    instance_name: String,
    ptr_expires_at: Option<Instant>,
    srv_records: Vec<MdnsSrvRecord>,
}

#[derive(Clone, Debug)]
struct MdnsSrvEndpoint {
    priority: u16,
    weight: u16,
    port: u16,
    target: String,
}

impl MdnsSrvEndpoint {
    fn same_endpoint(&self, other: &Self) -> bool {
        self.port == other.port
        && self
        .target
        .trim_end_matches('.')
        .eq_ignore_ascii_case(other.target.trim_end_matches('.'))
    }

    fn same_record(&self, other: &Self) -> bool {
        self.same_endpoint(other) && self.priority == other.priority && self.weight == other.weight
    }
}

struct MdnsSrvRecord {
    endpoint: MdnsSrvEndpoint,
    received_at: Instant,
    expires_at: Instant,
    superseded: bool,
}

impl SmbService {
    fn record_srv(&mut self, endpoint: &MdnsSrvEndpoint, record: &MdnsRecord, now: Instant) {
        // Remember superseded bindings for this scan so late repeats cannot reintroduce them.
        self.srv_records
            .retain(|entry| entry.superseded || entry.expires_at > now);
        let existing = self
            .srv_records
            .iter_mut()
            .find(|entry| entry.endpoint.same_record(endpoint));
        if record.ttl == 0 {
            if let Some(entry) = existing {
                entry.expires_at = entry.expires_at.min(now + MDNS_GOODBYE_GRACE);
            }
            return;
        }

        let expires_at = now + Duration::from_secs(u64::from(record.ttl));
        if let Some(entry) = existing {
            // A late non-flush answer cannot rescue an SRV superseded by a different binding.
            if !entry.superseded || record.cache_flush {
                entry.received_at = now;
                entry.expires_at = expires_at;
                entry.superseded = false;
            }
        } else {
            self.srv_records.push(MdnsSrvRecord {
                endpoint: endpoint.clone(),
                received_at: now,
                expires_at,
                superseded: false,
            });
        }
    }

    fn flush_older_srv(&mut self, now: Instant) {
        for entry in &mut self.srv_records {
            if now.saturating_duration_since(entry.received_at) > MDNS_CACHE_FLUSH_GRACE {
                entry.superseded = true;
            }
        }
    }

    fn resolved_srv(&self, now: Instant) -> Option<&MdnsSrvEndpoint> {
        if self.ptr_expires_at.is_none_or(|time| time <= now) {
            return None;
        }
        let mut candidates = self
            .srv_records
            .iter()
            .filter(|entry| entry.expires_at > now && !entry.superseded);
        let endpoint = &candidates.next()?.endpoint;
        candidates
        .all(|entry| entry.endpoint.same_endpoint(endpoint))
        .then_some(endpoint)
    }
}

#[derive(Debug)]
enum MdnsRecordData {
    Ptr(String),
    Srv(MdnsSrvEndpoint),
    A(Ipv4Addr),
    Aaaa,
    Other,
}

#[derive(Debug)]
struct MdnsRecord {
    name: String,
    data: MdnsRecordData,
    cache_flush: bool,
    ttl: u32,
}

struct MdnsIpv4Record {
    address: Ipv4Addr,
    received_at: Instant,
    expires_at: Instant,
    flush_at: Option<Instant>,
    confirmed_at: Option<Instant>,
    standalone_flush_at: Option<Instant>,
}

#[derive(Default)]
struct MdnsIpv4Cache {
    hosts: HashMap<String, Vec<MdnsIpv4Record>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MdnsDiscoveryPhase {
    Live,
    Final,
}

impl MdnsIpv4Cache {
    fn record_response(&mut self, records: &[MdnsRecord], received_at: Instant) {
        let smb_targets: HashSet<_> = records
            .iter()
            .filter_map(|record| {
                let MdnsRecordData::Srv(endpoint) = &record.data else {
                    return None;
                };
                (record.ttl != 0 && is_smb_srv(&normalize_dns_name(&record.name), endpoint))
                .then(|| normalize_dns_name(&endpoint.target))
            })
            .collect();
        let mut flush_hosts = HashSet::new();
        for record in records {
            let MdnsRecordData::A(address) = record.data else {
                continue;
            };
            let hostname = normalize_dns_name(&record.name);
            if record.ttl == 0 {
                if let Some(entry) = self.hosts.get_mut(&hostname).and_then(|addresses| {
                    addresses.iter_mut().find(|entry| entry.address == address)
                }) {
                    entry.expires_at = entry.expires_at.min(received_at + MDNS_GOODBYE_GRACE);
                }
                continue;
            }
            let expires_at = received_at + Duration::from_secs(u64::from(record.ttl));
            let confirmed = smb_targets.contains(&hostname);
            let confirmed_at = confirmed.then_some(received_at);
            let standalone_flush_at = (record.cache_flush && !confirmed).then_some(received_at);
            if record.cache_flush {
                flush_hosts.insert(hostname.clone());
            }
            let addresses = self.hosts.entry(hostname).or_default();
            addresses.retain(|entry| {
                entry.expires_at > received_at && entry.flush_at.is_none_or(|time| time > received_at)
            });
            if let Some(entry) = addresses
                .iter_mut()
                .find(|entry| entry.address == address && entry.flush_at.is_none())
            {
                entry.received_at = received_at;
                entry.expires_at = expires_at;
                entry.confirmed_at = confirmed_at.or(entry.confirmed_at);
                entry.standalone_flush_at = standalone_flush_at.or(entry.standalone_flush_at);
            } else {
                addresses.retain(|entry| entry.address != address);
                addresses.push(MdnsIpv4Record {
                    address,
                    received_at,
                    expires_at,
                    flush_at: None,
                    confirmed_at,
                    standalone_flush_at,
                });
            }
        }

        // Refresh the whole response first so ordering within one RRset cannot flush a member.
        // Keep records from the last second so an RRset sent as a short packet burst also survives.
        for hostname in flush_hosts {
            if let Some(addresses) = self.hosts.get_mut(&hostname) {
                for entry in addresses {
                    if received_at.saturating_duration_since(entry.received_at) > MDNS_CACHE_FLUSH_GRACE
                    {
                        entry
                            .flush_at
                            .get_or_insert(received_at + MDNS_CACHE_FLUSH_GRACE);
                    }
                }
            }
        }
    }

    fn resolved_address(
        &self,
        hostname: &str,
        phase: MdnsDiscoveryPhase,
        now: Instant,
    ) -> Option<Ipv4Addr> {
        let available = self
            .hosts
            .get(&normalize_dns_name(hostname))?
            .iter()
            .filter(|entry| entry.expires_at > now && entry.flush_at.is_none());
        // A newer standalone cache-flush answer for a different address invalidates
        // older confirmation while both addresses remain in the cache-flush grace period.
        let standalone_flushes = available
            .clone()
            .filter_map(|entry| entry.standalone_flush_at.map(|time| (entry.address, time)));
        let latest_flush = standalone_flushes.clone().max_by_key(|&(_, time)| time);
        let previous_flush = latest_flush.and_then(|(latest, _)| {
            standalone_flushes
            .filter_map(|(address, time)| (address != latest).then_some(time))
            .max()
        });
        let mut confirmed = available.clone().filter(|entry| {
            let Some(confirmed_at) = entry.confirmed_at else {
                return false;
            };
            let competing_flush = latest_flush.and_then(|(address, time)| {
                if address == entry.address {
                    previous_flush
                } else {
                    Some(time)
                }
            });
            competing_flush.is_none_or(|time| time <= confirmed_at)
        });
        if let Some(entry) = confirmed.next() {
            return confirmed.next().is_none().then_some(entry.address);
        }
        if phase == MdnsDiscoveryPhase::Live {
            return None;
        }
        let mut addresses = available;
        let address = addresses.next()?.address;
        addresses.next().is_none().then_some(address)
    }
}

type MdnsQuestions = Vec<(String, u16)>;

#[derive(Default)]
struct MdnsDiscoveryCache {
    services: HashMap<String, SmbService>,
    host_addresses: MdnsIpv4Cache,
    queried_services: HashSet<String>,
    queried_hosts: HashSet<String>,
}

impl MdnsDiscoveryCache {
    fn record_response(&mut self, records: &[MdnsRecord], now: Instant) -> (MdnsQuestions, MdnsQuestions) {
        self.host_addresses.record_response(records, now);
        let mut service_queries = Vec::new();
        let mut host_queries = Vec::new();
        let mut flushed_services = HashSet::new();

        for record in records {
            match &record.data {
                MdnsRecordData::Ptr(instance) => {
                    let key = normalize_dns_name(instance);
                    if !record.name.eq_ignore_ascii_case(SMB_SERVICE_NAME) || !is_smb_instance(&key) {
                        continue;
                    }
                    if record.ttl == 0 {
                        if let Some(service) = self.services.get_mut(&key) {
                            service.ptr_expires_at =
                                service.ptr_expires_at.map(|time| time.min(now + MDNS_GOODBYE_GRACE));
                        }
                        continue;
                    }
                    let service = self.services.entry(key.clone()).or_insert_with(|| SmbService {
                        instance_name: instance.clone(),
                        ..Default::default()
                    });
                    service.ptr_expires_at = Some(now + Duration::from_secs(u64::from(record.ttl)));
                    if self.queried_services.insert(key) {
                        service_queries.push((instance.clone(), DNS_TYPE_SRV));
                    }
                }
                MdnsRecordData::Srv(endpoint) => {
                    let key = normalize_dns_name(&record.name);
                    if !is_smb_srv(&key, endpoint) {
                        continue;
                    }
                    if record.ttl == 0 {
                        if let Some(service) = self.services.get_mut(&key) {
                            service.record_srv(endpoint, record, now);
                        }
                        continue;
                    }
                    let service = self.services.entry(key.clone()).or_insert_with(|| SmbService {
                        instance_name: record.name.clone(),
                        ..Default::default()
                    });
                    service.record_srv(endpoint, record, now);
                    if record.cache_flush {
                        flushed_services.insert(key);
                    }
                    if self.queried_hosts.insert(normalize_dns_name(&endpoint.target)) {
                        host_queries.push((endpoint.target.clone(), DNS_TYPE_A));
                        host_queries.push((endpoint.target.clone(), DNS_TYPE_AAAA));
                    }
                }
                MdnsRecordData::A(_) | MdnsRecordData::Aaaa | MdnsRecordData::Other => {}
            }
        }

        // All members of a cache-flush RRset in this response are refreshed before aging older ones.
        for key in flushed_services {
            if let Some(service) = self.services.get_mut(&key) {
                service.flush_older_srv(now);
            }
        }
        (service_queries, host_queries)
    }
}

pub async fn discover_devices_with_callback<F>(
    deadline: Instant,
    on_device: F,
) -> Result<Vec<SmbDevice>, String>
    where
    F: FnMut(SmbDevice),
    {
        let live_discoveries = Mutex::new((HashMap::new(), on_device));
        let report = |device: SmbDevice| {
            let mut state = live_discoveries.lock().expect("SMB discovery state poisoned");
            let (devices, on_device) = &mut *state;
            if let Some(merged) = merge_discovered_device(devices, device) {
                on_device(merged.clone());
            }
        };
        let mut netbios_devices = Vec::new();
        let (mdns, netbios) = tokio::join!(
            discover_mdns_devices_with_callback(deadline, report),
            netbios::discover_devices_with_callback(deadline, |device| {
                report(device.clone());
                netbios_devices.push(device);
            }),
        );

        let mut devices = HashMap::new();
        for device in netbios_devices {
            merge_discovered_device(&mut devices, device);
        }
        if let Ok(mdns_devices) = &mdns {
            for device in mdns_devices {
                merge_discovered_device(&mut devices, device.clone());
            }
        }

        if let Err(error) = &mdns {
            log::warn!("SMB mDNS discovery failed: {error}");
        }
        if let Err(error) = &netbios {
            log::warn!("SMB NetBIOS discovery failed: {error}");
        }
        if let (Err(mdns), Err(netbios)) = (mdns, netbios) {
            if devices.is_empty() {
                return Err(format!("mDNS: {mdns}; NetBIOS: {netbios}"));
            }
        }

        let mut devices = devices.into_values().collect::<Vec<_>>();
        devices.sort_by(|a, b| {
            a.friendly_name
            .as_deref()
            .unwrap_or(&a.instance_name)
            .cmp(b.friendly_name.as_deref().unwrap_or(&b.instance_name))
            .then_with(|| a.location.cmp(&b.location))
        });
        Ok(devices)
    }

fn merge_discovered_device(
    devices: &mut HashMap<(String, u16), SmbDevice>,
    mut device: SmbDevice,
) -> Option<&SmbDevice> {
    let url = Url::parse(&device.location).ok()?;
    if url.scheme() != "smb"
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.path(), "" | "/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let host = url.host_str()?;
    let endpoint = (normalize_dns_name(host), url.port().unwrap_or(445));
    match devices.entry(endpoint) {
        Entry::Vacant(entry) => Some(entry.insert(device)),
        Entry::Occupied(entry) => {
            let existing = entry.into_mut();
            let existing_rank = (existing.service_type != SMB_SERVICE_NAME, &existing.instance_name);
            let device_rank = (device.service_type != SMB_SERVICE_NAME, &device.instance_name);
            let replace_display = device_rank < existing_rank;
            let previous_alias_count = existing.smb_aliases.len();
            existing.smb_aliases.append(&mut device.smb_aliases);
            existing.smb_aliases.sort_unstable();
            existing.smb_aliases.dedup();
            let aliases_changed = existing.smb_aliases.len() != previous_alias_count;
            if replace_display {
                device.smb_aliases = std::mem::take(&mut existing.smb_aliases);
                *existing = device;
            }
            (replace_display || aliases_changed).then_some(existing)
        }
    }
}

async fn discover_mdns_devices_with_callback<F>(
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
        let mut cache = MdnsDiscoveryCache::default();
        let mut emitted_instances = HashSet::new();
        let mut packets = 0usize;
        let mut scan_error = None;

        while Instant::now() < deadline {
            let (len, _) = match time::timeout_at(deadline, socket.recv_from(&mut buffer)).await {
                Ok(Ok(received)) => received,
                Ok(Err(error)) => {
                    scan_error = Some(format!("Failed to receive SMB mDNS response: {error}"));
                    break;
                }
                Err(_) => break,
            };
            let received_at = Instant::now();
            packets += 1;

            let records = match parse_mdns_records(&buffer[..len]) {
                Ok(records) => records,
                Err(error) => {
                    log::debug!("Malformed SMB mDNS response ignored: {}", error);
                    continue;
                }
            };
            let (service_queries, host_queries) = cache.record_response(&records, received_at);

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
                if let Err(error) = query {
                    scan_error = Some(error);
                    break;
                }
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
                    if let Err(error) = query {
                        scan_error = Some(error);
                        break;
                    }
                }
            }

            let report_time = Instant::now();
            for (instance, service) in &cache.services {
                if emitted_instances.contains(instance) {
                    continue;
                }
                if let Some(device) =
                    service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, report_time)
                {
                    emitted_instances.insert(instance.clone());
                    on_device(device);
                }
            }
        }

        let devices = finish_mdns_discovery(&cache, &emitted_instances, Instant::now(), on_device);
        log::info!(
            "SMB mDNS scan finished: discovered={}, packets={}",
            devices.len(),
            packets
        );
        if let Some(error) = scan_error {
            if devices.is_empty() {
                return Err(error);
            }
            log::warn!("SMB mDNS discovery finished with partial results: {error}");
        }
        Ok(devices)
    }

fn finish_mdns_discovery(
    cache: &MdnsDiscoveryCache,
    emitted_instances: &HashSet<String>,
    now: Instant,
    mut on_device: impl FnMut(SmbDevice),
) -> Vec<SmbDevice> {
    let mut devices = Vec::new();
    for (instance, service) in &cache.services {
        if let Some(device) =
            service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Final, now)
        {
            if !emitted_instances.contains(instance) {
                on_device(device.clone());
            }
            devices.push(device);
        }
    }
    devices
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

pub(crate) fn playback_open_url(
    connection: &NetworkConnectionRecord,
    playback_url: &str,
) -> Result<String, String> {
    let connection = parse_smb_connection(connection)?;
    if connection.username.is_empty() && connection.password.is_empty() {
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
    let domain = if connection.domain.is_empty() {
        String::new()
    } else {
        format!("{};", encode_smb_userinfo(&connection.domain))
    };
    let username = if connection.username.is_empty() {
        percent_encode(&default_smb_username(), SMB_USERINFO_ENCODE_SET).to_string()
    } else {
        encode_smb_userinfo(&connection.username)
    };
    Ok(format!(
        "smb://{}{}:{}@{}{}",
        domain,
        username,
        encode_smb_userinfo(&connection.password),
        authority,
        suffix
    ))
}

pub(crate) fn default_smb_username() -> Vec<u8> {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "ios"))]
        {
            use std::ffi::CStr;
            use std::os::raw::{c_char, c_int};

            unsafe extern "C" {
                fn getlogin_r(buffer: *mut c_char, size: usize) -> c_int;
            }

            let mut buffer = [0; 1024];
            if unsafe { getlogin_r(buffer.as_mut_ptr().cast(), buffer.len()) } == 0 {
                if let Ok(username) = CStr::from_bytes_until_nul(&buffer) {
                    return username.to_bytes().to_vec();
                }
            }
        }
    b"Guest".to_vec()
}

pub(crate) fn direct_url_userinfo(source: &str) -> Option<&str> {
    let (scheme, rest) = source.trim().split_once(':')?;
    if !scheme.eq_ignore_ascii_case("smb") {
        return None;
    }
    rest.strip_prefix("//")
    .and_then(|authority_and_path| authority_and_path.split(['/', '?', '#']).next())
    .and_then(|authority| authority.rsplit_once('@'))
    .map(|(userinfo, _)| userinfo)
}

pub(crate) fn direct_open_url(source: &str, url: &Url) -> String {
    let Some(raw_userinfo) = direct_url_userinfo(source) else {
        return url.to_string();
    };
    let (raw_username, has_password) = match raw_userinfo.split_once(':') {
        Some((username, _)) => (username, true),
        None => (raw_userinfo, false),
    };
    // Restore only the raw workgroup separator and explicit password delimiter.
    // All other userinfo is encoded before reaching the native SMB parser.
    let (domain, mut username) = if let Some((domain, username)) = raw_username.split_once(';') {
        (normalize_smb_userinfo(domain), normalize_smb_userinfo(username))
    } else {
        (String::new(), normalize_smb_userinfo(url.username()))
    };
    let password = normalize_smb_userinfo(url.password().unwrap_or_default());
    let suffix = &url[url::Position::BeforeHost..];
    if username.is_empty() && password.is_empty() {
        return format!("smb://{suffix}");
    }
    if username.is_empty() {
        username = percent_encode(&default_smb_username(), SMB_USERINFO_ENCODE_SET).to_string();
    }
    let mut userinfo = String::new();
    if !domain.is_empty() {
        userinfo.push_str(&domain);
        userinfo.push(';');
    }
    userinfo.push_str(&username);
    if has_password {
        userinfo.push(':');
        userinfo.push_str(&password);
    }
    format!("smb://{userinfo}@{suffix}")
}

fn normalize_smb_userinfo(value: &str) -> String {
    let value = value.replace(['\t', '\r', '\n'], "");
    let decoded = percent_decode_str(&value).collect::<Vec<_>>();
    percent_encode(&decoded, SMB_USERINFO_ENCODE_SET).to_string()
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
        if !creds.username.is_empty() || !creds.password.is_empty() {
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
    if connection.smb_use_explicit_credentials != Some(true) {
        if username.is_empty() && !url.username().is_empty() {
            username = percent_decode_str(url.username()).decode_utf8_lossy().to_string();
        }
        if password.is_empty() {
            if let Some(url_password) = url.password() {
                password = percent_decode_str(url_password).decode_utf8_lossy().to_string();
            }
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
    if packet.len() < 12 || packet[2] & 0x80 == 0 {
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
        let class = read_u16(packet, offset)?;
        offset += 2;
        let ttl = read_u32(packet, offset)?;
        offset += 4;
        let data_len = read_u16(packet, offset)? as usize;
        offset += 2;
        if offset + data_len > packet.len() {
            break;
        }
        let data_offset = offset;
        let data_end = offset + data_len;
        offset = data_end;
        if class & !DNS_CACHE_FLUSH != DNS_CLASS_IN {
            continue;
        }

        let data = match record_type {
            DNS_TYPE_PTR => {
                let (value, end) = read_dns_name(packet, data_offset)?;
                if end != data_end {
                    continue;
                }
                MdnsRecordData::Ptr(value)
            }
            DNS_TYPE_SRV => {
                if data_len < 7 {
                    MdnsRecordData::Other
                } else {
                    let (target, end) = read_dns_name(packet, data_offset + 6)?;
                    if end != data_end {
                        continue;
                    }
                    MdnsRecordData::Srv(MdnsSrvEndpoint {
                        priority: read_u16(packet, data_offset)?,
                        weight: read_u16(packet, data_offset + 2)?,
                        port: read_u16(packet, data_offset + 4)?,
                        target,
                    })
                }
            }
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
        records.push(MdnsRecord {
            name,
            data,
            cache_flush: class & DNS_CACHE_FLUSH != 0,
            ttl,
        });
    }

    Ok(records)
}

fn is_smb_instance(normalized_name: &str) -> bool {
    normalized_name
    .strip_suffix(SMB_SERVICE_NAME)
    .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.') && dns_labels(prefix).len() == 1)
}

fn is_smb_srv(normalized_name: &str, endpoint: &MdnsSrvEndpoint) -> bool {
    let target = endpoint.target.trim_end_matches('.');
    is_smb_instance(normalized_name)
    && endpoint.port != 0
    && !target.is_empty()
    && !target.contains('\\')
    && target.parse::<std::net::IpAddr>().is_err()
}

fn service_to_device(
    service: &SmbService,
    host_addresses: &MdnsIpv4Cache,
    phase: MdnsDiscoveryPhase,
    now: Instant,
) -> Option<SmbDevice> {
    let endpoint = service.resolved_srv(now)?;
    let target = trim_trailing_dot(&endpoint.target);
    let port = endpoint.port;
    let address = host_addresses.resolved_address(&target, phase, now);
    let host = if let Some(address) = address {
        address.to_string()
    } else if phase == MdnsDiscoveryPhase::Final {
        target.clone()
    } else {
        return None;
    };
    let location = if port == 445 {
        format!("smb://{}/", host)
    } else {
        format!("smb://{}:{}/", host, port)
    };
    let friendly_name = service_label(&service.instance_name);
    let smb_aliases = if address.is_some() {
        vec![DiscoveredSmbAlias {
            hostname: normalize_dns_name(&target),
            usn: normalize_dns_name(&service.instance_name),
        }]
    } else {
        Vec::new()
    };

    Some(SmbDevice {
        instance_name: service.instance_name.clone(),
        location,
        friendly_name,
        server: Some(target),
        service_type: SMB_SERVICE_NAME.to_string(),
        smb_aliases,
    })
}

fn service_label(instance_name: &str) -> Option<String> {
    let label = dns_labels(instance_name).into_iter().next()?;
    let label = label.trim();
    (!label.is_empty()).then(|| label.to_string())
}

fn dns_labels(name: &str) -> Vec<String> {
    let mut labels = Vec::new();
    let mut label = String::new();
    let mut characters = name.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => label.push(characters.next().unwrap_or('\\')),
            '.' => labels.push(std::mem::take(&mut label)),
            _ => label.push(character),
        }
    }
    if !label.is_empty() {
        labels.push(label);
    }
    labels
}

fn encode_dns_name(name: &str, packet: &mut Vec<u8>) -> Result<(), String> {
    for label in dns_labels(name) {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(format!("Invalid mDNS label length: {}", bytes.len()));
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
        if len > 63 || end > packet.len() {
            return Err("Malformed mDNS packet: truncated label".to_string());
        }
        let mut label = String::new();
        for character in String::from_utf8_lossy(&packet[cursor..end]).chars() {
            if matches!(character, '.' | '\\') {
                label.push('\\');
            }
            label.push(character);
        }
        labels.push(label);
        cursor = end;
    }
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
            smb_use_explicit_credentials: None,
            default_path: "/".to_string(),
            tls_certificate_der: None,
            added_order: None,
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
        let with_creds = playback_open_url(&conn, &url).unwrap();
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

    #[test]
    fn smb_playback_preserves_effective_credentials_for_each_saved_connection() {
        let mut connection = NetworkConnectionRecord {
            id: "fixture".into(),
            label: "Test SMB connection".into(),
            protocol: "smb".into(),
            base_url: "smb://WORKGROUP%3Bfixture:embedded%20password@nas.test/share/".into(),
            username: String::new(),
            password: String::new(),
            smb_use_explicit_credentials: None,
            default_path: "/".into(),
            tls_certificate_der: None,
            added_order: None,
        };
        let url = build_playback_url(&connection, "/file.mkv").unwrap();
        assert_eq!(url, "smb://nas.test/share/file.mkv");
        assert_eq!(
            playback_open_url(&connection, &url).unwrap(),
            "smb://WORKGROUP;fixture:embedded%20password@nas.test/share/file.mkv",
        );

        connection.username = "other".into();
        connection.password = "saved@password".into();
        assert_eq!(
            playback_open_url(&connection, &url).unwrap(),
            "smb://other:saved%40password@nas.test/share/file.mkv",
        );

        connection.smb_use_explicit_credentials = Some(true);
        connection.password.clear();
        assert_eq!(
            playback_open_url(&connection, &url).unwrap(),
            "smb://other:@nas.test/share/file.mkv",
        );
        let parsed = parse_smb_connection(&connection).unwrap();
        assert_eq!(parsed.username, "other");
        assert_eq!(parsed.password, "");

        connection.username.clear();
        assert_eq!(playback_open_url(&connection, &url).unwrap(), url);
        let parsed = parse_smb_connection(&connection).unwrap();
        assert_eq!(parsed.username, "");

        connection.password = "password-only@".into();
        let open_url = Url::parse(&playback_open_url(&connection, &url).unwrap()).unwrap();
        assert_eq!(percent_decode_str(open_url.username()).collect::<Vec<_>>(), default_smb_username());
        assert_eq!(open_url.password(), Some("password-only%40"));
    }

    fn discovered_device(name: &str, location: &str, service_type: &str) -> SmbDevice {
        SmbDevice {
            instance_name: name.into(),
            location: location.into(),
            friendly_name: Some(name.into()),
            server: None,
            service_type: service_type.into(),
            smb_aliases: Vec::new(),
        }
    }

    fn mdns_address(host: &str, address: Ipv4Addr, cache_flush: bool) -> MdnsRecord {
        MdnsRecord { name: host.into(), data: MdnsRecordData::A(address), cache_flush, ttl: 120 }
    }

    fn mdns_ptr(instance: &str) -> MdnsRecord {
        MdnsRecord {
            name: SMB_SERVICE_NAME.into(),
            data: MdnsRecordData::Ptr(instance.into()),
            cache_flush: false,
            ttl: 120,
        }
    }

    fn mdns_srv(instance: &str, target: &str, port: u16, cache_flush: bool) -> MdnsRecord {
        MdnsRecord {
            name: instance.into(),
            data: MdnsRecordData::Srv(MdnsSrvEndpoint {
                priority: 0,
                weight: 0,
                port,
                target: target.into(),
            }),
            cache_flush,
            ttl: 120,
        }
    }

    fn mdns_snapshot(cache: &MdnsDiscoveryCache, now: Instant) -> Vec<SmbDevice> {
        finish_mdns_discovery(cache, &HashSet::new(), now, |_| {})
    }

    #[test]
    fn discovery_prefers_mdns_for_the_same_endpoint_in_either_order() {
        let netbios = discovered_device("CAT", "smb://192.0.2.29/", "netbios");
        let mdns = discovered_device("cat.local", "smb://192.0.2.29:445/", SMB_SERVICE_NAME);

        for (first, second) in [(&netbios, &mdns), (&mdns, &netbios)] {
            let mut devices = HashMap::new();
            assert!(merge_discovered_device(&mut devices, first.clone()).is_some());
            assert_eq!(
                merge_discovered_device(&mut devices, second.clone()).is_some(),
                first.service_type == "netbios",
            );
            assert_eq!(devices.len(), 1);
            assert_eq!(devices.values().next().unwrap().instance_name, mdns.instance_name);
        }
    }

    #[test]
    fn discovery_keeps_all_verified_aliases_for_the_same_endpoint_in_either_order() {
        let mut primary = discovered_device("Primary", "smb://192.0.2.29/", SMB_SERVICE_NAME);
        primary.smb_aliases.push(DiscoveredSmbAlias {
            hostname: "primary.local".into(),
            usn: "primary._smb._tcp.local".into(),
        });
        let mut secondary = discovered_device("Secondary", "smb://192.0.2.29:445/", SMB_SERVICE_NAME);
        secondary.smb_aliases.push(DiscoveredSmbAlias {
            hostname: "secondary.local".into(),
            usn: "secondary._smb._tcp.local".into(),
        });
        let expected = [primary.smb_aliases[0].clone(), secondary.smb_aliases[0].clone()];
        for (first, second) in [(&primary, &secondary), (&secondary, &primary)] {
            let mut devices = HashMap::new();
            merge_discovered_device(&mut devices, first.clone()).unwrap();
            let merged = merge_discovered_device(&mut devices, second.clone()).unwrap();
            assert_eq!(merged.instance_name, primary.instance_name);
            assert_eq!(merged.smb_aliases, expected);
            assert!(merge_discovered_device(&mut devices, secondary.clone()).is_none());
            assert_eq!(devices.len(), 1);
        }
    }

    #[test]
    fn discovery_keeps_distinct_endpoints_with_the_same_name() {
        let mut devices = HashMap::new();
        for location in ["smb://192.0.2.29/", "smb://192.0.2.30/", "smb://192.0.2.29:1445/"] {
            let device = discovered_device("CAT", location, "netbios");
            assert!(merge_discovered_device(&mut devices, device).is_some());
        }
        assert_eq!(devices.len(), 3);
    }

    #[test]
    fn mdns_uses_only_advertised_smb_instances_and_retains_early_addresses() {
        assert!(is_smb_instance("cat._smb._tcp.local"));
        assert!(!is_smb_instance("cat.invalid._smb._tcp.local"));
        assert!(!is_smb_instance("cat._device-info._tcp.local"));
        assert!(!is_smb_instance("_smb._tcp.local"));

        let now = Instant::now();
        let instance = "CAT._smb._tcp.local";
        let mut cache = MdnsDiscoveryCache::default();
        cache.record_response(&[mdns_address("cat.local", Ipv4Addr::new(192, 0, 2, 29), false)], now);
        cache.record_response(&[mdns_srv(instance, "CAT.local.", 445, true)], now);
        assert!(mdns_snapshot(&cache, now).is_empty());

        cache.record_response(&[mdns_ptr(instance)], now);
        let service = &cache.services["cat._smb._tcp.local"];
        assert!(service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, now).is_none());
        let resolved = mdns_snapshot(&cache, now).pop().unwrap();
        assert_eq!(resolved.location, "smb://192.0.2.29/");
        assert_eq!(resolved.smb_aliases, [DiscoveredSmbAlias {
            hostname: "cat.local".into(),
            usn: "cat._smb._tcp.local".into(),
        }]);

        let empty_addresses = MdnsIpv4Cache::default();
        let sparse = service_to_device(service, &empty_addresses, MdnsDiscoveryPhase::Final, now).unwrap();
        assert_eq!(sparse.location, "smb://CAT.local/");
        assert_eq!(sparse.server.as_deref(), Some("CAT.local"));
        assert!(sparse.smb_aliases.is_empty());

        let mut ptr_only = MdnsDiscoveryCache::default();
        ptr_only.record_response(&[mdns_ptr(instance)], now);
        assert!(mdns_snapshot(&ptr_only, now).is_empty());
    }

    #[test]
    fn mdns_ptr_queries_preserve_literal_dots_in_instance_labels() {
        let owner = b"\x0aOffice.NAS\x04_smb\x04_tcp\x05local\0";
        let mut packet = vec![0; 12];
        packet[2] = 0x84;
        packet[7] = 1;
        encode_dns_name(SMB_SERVICE_NAME, &mut packet).unwrap();
        packet.extend_from_slice(&DNS_TYPE_PTR.to_be_bytes());
        packet.extend_from_slice(&DNS_CLASS_IN.to_be_bytes());
        packet.extend_from_slice(&120u32.to_be_bytes());
        packet.extend_from_slice(&(owner.len() as u16).to_be_bytes());
        packet.extend_from_slice(owner);

        let mut cache = MdnsDiscoveryCache::default();
        let records = parse_mdns_records(&packet).unwrap();
        let (questions, _) = cache.record_response(&records, Instant::now());
        assert_eq!(questions, [(r"Office\.NAS._smb._tcp.local".into(), DNS_TYPE_SRV)]);
        let mut encoded_owner = Vec::new();
        encode_dns_name(&questions[0].0, &mut encoded_owner).unwrap();
        assert_eq!(encoded_owner, owner);
        assert_eq!(service_label(&questions[0].0).as_deref(), Some("Office.NAS"));
    }

    #[test]
    fn mdns_parser_preserves_ttl_and_cache_flush_bit() {
        let mut packet = vec![0; 12];
        packet[2] = 0x84;
        packet[7] = 3;
        for (class, ttl, last_octet) in [
            (DNS_CLASS_IN, 120u32, 29),
            (DNS_CLASS_IN | DNS_CACHE_FLUSH, 0, 30),
            (3 | DNS_CACHE_FLUSH, 120, 31),
        ] {
            encode_dns_name("cat.local", &mut packet).unwrap();
            packet.extend_from_slice(&DNS_TYPE_A.to_be_bytes());
            packet.extend_from_slice(&class.to_be_bytes());
            packet.extend_from_slice(&ttl.to_be_bytes());
            packet.extend_from_slice(&4u16.to_be_bytes());
            packet.extend_from_slice(&[192, 0, 2, last_octet]);
        }

        let records = parse_mdns_records(&packet).unwrap();
        assert_eq!(records.len(), 2);
        assert!(!records[0].cache_flush);
        assert_eq!(records[0].ttl, 120);
        assert!(matches!(records[0].data, MdnsRecordData::A(ip) if ip == Ipv4Addr::new(192, 0, 2, 29)));
        assert!(records[1].cache_flush);
        assert_eq!(records[1].ttl, 0);
        assert!(matches!(records[1].data, MdnsRecordData::A(ip) if ip == Ipv4Addr::new(192, 0, 2, 30)));
    }

    #[test]
    fn mdns_address_cache_replaces_old_answers_without_losing_a_multi_address_set() {
        let host = "cat.local";
        let old = Ipv4Addr::new(192, 0, 2, 29);
        let primary = Ipv4Addr::new(192, 0, 2, 30);
        let secondary = Ipv4Addr::new(192, 0, 2, 31);
        let now = Instant::now();
        let refresh = now + Duration::from_millis(1100);
        let mut cache = MdnsIpv4Cache::default();
        cache.record_response(&[mdns_address(host, old, false)], now);
        assert_eq!(cache.resolved_address(host, MdnsDiscoveryPhase::Final, now), Some(old));

        cache.record_response(&[mdns_address(host, primary, true)], refresh);
        assert_eq!(cache.resolved_address(host, MdnsDiscoveryPhase::Final, refresh), Some(primary));
        let next = refresh + Duration::from_millis(100);
        cache.record_response(&[mdns_address(host, secondary, true)], next);
        assert_eq!(cache.resolved_address(host, MdnsDiscoveryPhase::Final, next), None);
        assert_eq!(cache.hosts[host].iter().filter(|entry| entry.flush_at.is_none()).count(), 2);

        let later = refresh + Duration::from_millis(1200);
        cache.record_response(&[
            mdns_address(host, secondary, true),
            mdns_address(host, primary, true),
        ], later);
        assert_eq!(cache.hosts[host].len(), 2);
        assert_eq!(cache.resolved_address(host, MdnsDiscoveryPhase::Final, later), None);

        cache.record_response(&[mdns_address(host, old, false)], later);
        cache.record_response(&[mdns_address(host, secondary, false)], later);
        assert_eq!(cache.resolved_address("CAT.local.", MdnsDiscoveryPhase::Final, later), None);
    }

    #[test]
    fn mdns_address_advertised_with_smb_srv_takes_precedence_over_an_early_address() {
        let host = "cat.local";
        let instance = "CAT._smb._tcp.local";
        let old = Ipv4Addr::new(192, 0, 2, 29);
        let current = Ipv4Addr::new(192, 0, 2, 30);
        let now = Instant::now();
        let mut cache = MdnsDiscoveryCache::default();
        cache.record_response(&[mdns_address(host, old, true)], now);
        assert_eq!(cache.host_addresses.resolved_address(host, MdnsDiscoveryPhase::Final, now), Some(old));

        let confirmed = now + Duration::from_millis(100);
        cache.record_response(&[
            mdns_address(host, current, true),
            mdns_ptr(instance),
            mdns_srv(instance, "CAT.local.", 445, true),
        ], confirmed);
        assert_eq!(cache.host_addresses.hosts[host].iter().filter(|entry| entry.flush_at.is_none()).count(), 2);
        assert_eq!(cache.host_addresses.resolved_address(host, MdnsDiscoveryPhase::Live, confirmed), Some(current));

        let repeated = now + Duration::from_millis(200);
        cache.record_response(&[mdns_address(host, old, false)], repeated);
        let service = &cache.services["cat._smb._tcp.local"];
        let live = service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, repeated).unwrap();
        assert_eq!(live.location, "smb://192.0.2.30/");
    }

    #[test]
    fn mdns_split_address_update_with_equal_evidence_uses_hostname_until_resolved() {
        let host = "cat.local";
        let instance = "CAT._smb._tcp.local";
        let old = Ipv4Addr::new(192, 0, 2, 29);
        let current = Ipv4Addr::new(192, 0, 2, 30);
        let now = Instant::now();
        let mut cache = MdnsDiscoveryCache::default();
        cache.record_response(&[mdns_ptr(instance), mdns_address(host, old, true)], now);

        let announced = now + Duration::from_millis(50);
        cache.record_response(&[mdns_srv(instance, host, 1445, true)], announced);
        let service = &cache.services["cat._smb._tcp.local"];
        assert!(service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, announced).is_none());

        let updated = now + Duration::from_millis(100);
        cache.record_response(&[mdns_address(host, current, true)], updated);
        let service = &cache.services["cat._smb._tcp.local"];
        assert!(service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, updated).is_none());
        let sparse = mdns_snapshot(&cache, updated).pop().unwrap();
        assert_eq!(sparse.location, "smb://cat.local:1445/");
        assert!(sparse.smb_aliases.is_empty());

        let confirmed = now + Duration::from_millis(1100);
        cache.record_response(&[mdns_address(host, current, true)], confirmed);
        let service = &cache.services["cat._smb._tcp.local"];
        assert!(service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, confirmed).is_none());
        let resolved = mdns_snapshot(&cache, confirmed).pop().unwrap();
        assert_eq!(resolved.location, "smb://192.0.2.30:1445/");
        assert_eq!(resolved.smb_aliases.len(), 1);
    }

    #[test]
    fn mdns_newer_standalone_flush_suspends_an_older_confirmed_address() {
        let host = "cat.local";
        let instance = "CAT._smb._tcp.local";
        let old = Ipv4Addr::new(192, 0, 2, 29);
        let current = Ipv4Addr::new(192, 0, 2, 30);
        let now = Instant::now();
        let srv = || mdns_srv(instance, host, 445, true);
        let mut cache = MdnsDiscoveryCache::default();
        cache.record_response(&[mdns_ptr(instance), srv(), mdns_address(host, old, true)], now);

        let repeated = now + Duration::from_millis(50);
        cache.record_response(&[mdns_address(host, old, true)], repeated);
        assert_eq!(cache.host_addresses.resolved_address(host, MdnsDiscoveryPhase::Live, repeated), Some(old));

        let conflicting = now + Duration::from_millis(100);
        cache.record_response(&[mdns_address(host, current, true)], conflicting);
        assert!(cache.host_addresses.resolved_address(host, MdnsDiscoveryPhase::Live, conflicting).is_none());
        let fallback = mdns_snapshot(&cache, conflicting).pop().unwrap();
        assert_eq!(fallback.location, "smb://cat.local/");
        assert!(fallback.smb_aliases.is_empty());

        let repeated = now + Duration::from_millis(150);
        cache.record_response(&[mdns_address(host, old, false)], repeated);
        assert_eq!(cache.host_addresses.resolved_address(host, MdnsDiscoveryPhase::Final, repeated), None);
        cache.record_response(&[srv(), mdns_address(host, current, true)], now + Duration::from_millis(200));
        let end = now + Duration::from_millis(250);
        cache.record_response(&[mdns_address(host, old, false)], end);
        assert_eq!(cache.host_addresses.hosts[host].iter().filter(|entry| entry.flush_at.is_none()).count(), 2);
        let resolved = mdns_snapshot(&cache, end).pop().unwrap();
        assert_eq!(resolved.location, "smb://192.0.2.30/");
        assert_eq!(resolved.smb_aliases.len(), 1);
    }

    #[test]
    fn mdns_final_snapshot_keeps_new_flush_srv_after_delayed_nonflush_answer() {
        let instance = "CAT._smb._tcp.local";
        let instance_key = "cat._smb._tcp.local";
        let old = Ipv4Addr::new(192, 0, 2, 29);
        let current = Ipv4Addr::new(192, 0, 2, 30);
        let now = Instant::now();
        let mut cache = MdnsDiscoveryCache::default();
        cache.record_response(&[
            mdns_ptr(instance),
            mdns_srv(instance, "old.local", 445, true),
            mdns_address("old.local", old, true),
        ], now);
        let service = &cache.services[instance_key];
        let live = service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, now).unwrap();
        assert_eq!(live.location, "smb://192.0.2.29/");

        cache.record_response(&[
            mdns_srv(instance, "new.local", 1445, true),
            mdns_address("new.local", current, true),
        ], now + Duration::from_millis(1100));
        cache.record_response(&[mdns_srv(instance, "old.local", 445, false)], now + Duration::from_millis(1200));
        let end = now + Duration::from_millis(2200);
        cache.record_response(&[mdns_srv(instance, "old.local", 445, false)], end);

        let emitted_instances = HashSet::from([instance_key.to_string()]);
        let devices = finish_mdns_discovery(&cache, &emitted_instances, end, |_| {
            panic!("already emitted instances should not emit another live event");
        });
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].instance_name, live.instance_name);
        assert_eq!(devices[0].location, "smb://192.0.2.30:1445/");
        assert_eq!(devices[0].smb_aliases[0].hostname, "new.local");

        let mut merged = HashMap::new();
        merge_discovered_device(&mut merged, discovered_device("CAT", "smb://192.0.2.29/", "netbios"));
        merge_discovered_device(&mut merged, devices.into_iter().next().unwrap());
        assert_eq!(merged.len(), 2);
        let netbios = &merged[&("192.0.2.29".to_string(), 445)];
        assert_eq!(netbios.service_type, "netbios");
        assert!(netbios.smb_aliases.is_empty());
    }

    #[test]
    fn mdns_conflicting_srv_records_produce_no_endpoint() {
        let instance = "CAT._smb._tcp.local";
        let now = Instant::now();
        let conflicting = now + Duration::from_millis(200);
        for cache_flush in [false, true] {
            let mut cache = MdnsDiscoveryCache::default();
            cache.record_response(&[
                mdns_ptr(instance),
                mdns_srv(instance, "cat.local", 445, true),
                mdns_address("cat.local", Ipv4Addr::new(192, 0, 2, 29), true),
            ], now);
            cache.record_response(&[mdns_srv(instance, "cat.local", 1445, cache_flush)], conflicting);
            let service = &cache.services["cat._smb._tcp.local"];
            assert!(service_to_device(service, &cache.host_addresses, MdnsDiscoveryPhase::Live, conflicting).is_none());
            assert!(mdns_snapshot(&cache, conflicting).is_empty());
        }
    }

    #[test]
    fn mdns_goodbyes_expire_matching_records_after_one_second_and_allow_rescue() {
        let instance = "CAT._smb._tcp.local";
        let host = "cat.local";
        let ip = Ipv4Addr::new(192, 0, 2, 29);
        let initial_records = || [mdns_ptr(instance), mdns_srv(instance, host, 445, true), mdns_address(host, ip, true)];
        let now = Instant::now();
        let withdrawn = now + Duration::from_millis(200);
        let end = withdrawn + MDNS_GOODBYE_GRACE;
        let netbios = discovered_device("CAT", "smb://192.0.2.29/", "netbios");

        for index in 0..3 {
            for rescue in [false, true] {
                let mut cache = MdnsDiscoveryCache::default();
                cache.record_response(&initial_records(), now);

                let mut goodbye = initial_records().into_iter().nth(index).unwrap();
                goodbye.ttl = 0;
                let withdrew_address = matches!(goodbye.data, MdnsRecordData::A(_));
                cache.record_response(&[goodbye], withdrawn);
                let just_before_expiry = end - Duration::from_millis(1);
                let during_grace = mdns_snapshot(&cache, just_before_expiry).pop().unwrap();
                assert_eq!(during_grace.location, "smb://192.0.2.29/");

                if rescue {
                    let positive = initial_records().into_iter().nth(index).unwrap();
                    cache.record_response(&[positive], just_before_expiry);
                    let rescued = mdns_snapshot(&cache, end).pop().unwrap();
                    assert_eq!(rescued.location, "smb://192.0.2.29/");
                    assert_eq!(rescued.smb_aliases.len(), 1);
                    continue;
                }

                let devices = mdns_snapshot(&cache, end);
                if withdrew_address {
                    assert_eq!(devices.len(), 1);
                    assert_eq!(devices[0].location, "smb://cat.local/");
                    assert!(devices[0].smb_aliases.is_empty());
                } else {
                    assert!(devices.is_empty());
                }
                let mut merged = HashMap::new();
                merge_discovered_device(&mut merged, netbios.clone());
                for device in devices {
                    merge_discovered_device(&mut merged, device);
                }
                let independent = &merged[&("192.0.2.29".to_string(), 445)];
                assert_eq!(independent.service_type, "netbios");
                assert!(independent.smb_aliases.is_empty());
            }
        }
    }
}
