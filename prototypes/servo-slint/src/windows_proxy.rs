use std::{
    ffi::{OsStr, c_void},
    io,
    net::{Ipv4Addr, SocketAddrV4},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};

use url::{Host, Url};
use windows_sys::{
    Win32::{
        Foundation::{FWP_E_ALREADY_EXISTS, FWP_E_FILTER_NOT_FOUND, HANDLE},
        NetworkManagement::WindowsFilteringPlatform::*,
        System::Rpc::RPC_C_AUTHN_WINNT,
    },
    core::GUID,
};

const EXE: &str = "route-protected.exe";
const SUBLAYER: GUID = GUID::from_u128(0x441d933f_709b_4727_9931_6f314c544de4);
const KEYS: [GUID; 4] = [
    GUID::from_u128(0x467e4f20_83ae_4594_aae0_a1523ceaf354),
    GUID::from_u128(0x72a06b26_0fb3_4f45_a153_ce56c6a70b73),
    GUID::from_u128(0x1b6500c4_6d06_4375_a8a3_8970047830d0),
    GUID::from_u128(0x3fca7ffd_788e_4be4_87df_ff765f54a7e6),
];

fn check(status: u32) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Windows Filtering Platform returned 0x{status:08X}"
        )))
    }
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

struct Engine(HANDLE);

impl Engine {
    fn open() -> io::Result<Self> {
        let mut handle = null_mut();
        // Windows allocates the engine handle and the Engine guard closes it.
        check(unsafe { FwpmEngineOpen0(null(), RPC_C_AUTHN_WINNT, null(), null(), &mut handle) })?;
        Ok(Self(handle))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { FwpmEngineClose0(self.0) };
    }
}

struct WfpMemory<T>(*mut T);

impl<T> Drop for WfpMemory<T> {
    fn drop(&mut self) {
        let mut allocation = self.0.cast::<c_void>();
        unsafe { FwpmFreeMemory0(&mut allocation) };
    }
}

fn app_id(image: &Path) -> io::Result<WfpMemory<FWP_BYTE_BLOB>> {
    let path = wide(image.as_os_str());
    let mut blob = null_mut();
    check(unsafe { FwpmGetAppIdFromFileName0(path.as_ptr(), &mut blob) })?;
    Ok(WfpMemory(blob))
}

fn protected_path() -> io::Result<std::path::PathBuf> {
    let path = std::env::current_exe()?;
    if !path
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.eq_ignore_ascii_case(EXE))
    {
        return Err(io::Error::other(
            "Use a separate copy named route-protected.exe",
        ));
    }
    Ok(path)
}

pub fn is_protected_image() -> bool {
    protected_path().is_ok()
}

fn endpoint(proxy: &Url) -> io::Result<SocketAddrV4> {
    let Some(Host::Ipv4(address)) = proxy.host() else {
        return Err(io::Error::other(
            "Windows WFP mode requires a numeric IPv4 proxy address",
        ));
    };
    Ok(SocketAddrV4::new(
        address,
        proxy.port_or_known_default().unwrap_or(80),
    ))
}

fn condition(
    key: GUID,
    match_type: FWP_MATCH_TYPE,
    data_type: FWP_DATA_TYPE,
    value: FWP_CONDITION_VALUE0_0,
) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        fieldKey: key,
        matchType: match_type,
        conditionValue: FWP_CONDITION_VALUE0 {
            r#type: data_type,
            Anonymous: value,
        },
    }
}

fn blocked_conditions(
    app: *mut FWP_BYTE_BLOB,
    ip: Ipv4Addr,
    port: u16,
) -> [Vec<FWPM_FILTER_CONDITION0>; 4] {
    let identity = condition(
        FWPM_CONDITION_ALE_APP_ID,
        FWP_MATCH_EQUAL,
        FWP_BYTE_BLOB_TYPE,
        FWP_CONDITION_VALUE0_0 { byteBlob: app },
    );
    // These are independent block rules so that failing any one criterion is enough.
    [
        vec![
            identity,
            condition(
                FWPM_CONDITION_IP_REMOTE_ADDRESS,
                FWP_MATCH_NOT_EQUAL,
                FWP_UINT32,
                FWP_CONDITION_VALUE0_0 {
                    uint32: u32::from(ip),
                },
            ),
        ],
        vec![
            identity,
            condition(
                FWPM_CONDITION_IP_REMOTE_PORT,
                FWP_MATCH_NOT_EQUAL,
                FWP_UINT16,
                FWP_CONDITION_VALUE0_0 { uint16: port },
            ),
        ],
        vec![
            identity,
            condition(
                FWPM_CONDITION_IP_PROTOCOL,
                FWP_MATCH_NOT_EQUAL,
                FWP_UINT8,
                FWP_CONDITION_VALUE0_0 { uint8: 6 },
            ),
        ],
        vec![identity],
    ]
}

fn layer(index: usize) -> GUID {
    if index == 3 {
        FWPM_LAYER_ALE_AUTH_CONNECT_V6
    } else {
        FWPM_LAYER_ALE_AUTH_CONNECT_V4
    }
}

fn install_rules(
    engine: &Engine,
    app: &WfpMemory<FWP_BYTE_BLOB>,
    address: SocketAddrV4,
) -> io::Result<()> {
    let mut name = wide(OsStr::new("ROUTE required proxy"));
    let sublayer = FWPM_SUBLAYER0 {
        subLayerKey: SUBLAYER,
        displayData: FWPM_DISPLAY_DATA0 {
            name: name.as_mut_ptr(),
            description: null_mut(),
        },
        flags: FWPM_SUBLAYER_FLAG_PERSISTENT,
        weight: u16::MAX,
        ..Default::default()
    };
    let status = unsafe { FwpmSubLayerAdd0(engine.0, &sublayer, null_mut()) };
    if status != FWP_E_ALREADY_EXISTS as u32 {
        check(status)?;
    }
    for (index, mut conditions) in blocked_conditions(app.0, *address.ip(), address.port())
        .into_iter()
        .enumerate()
    {
        let key = KEYS[index];
        let mut existing = null_mut();
        let status = unsafe { FwpmFilterGetByKey0(engine.0, &key, &mut existing) };
        if status != FWP_E_FILTER_NOT_FOUND as u32 {
            check(status)?;
            let previous = WfpMemory(existing);
            let filter = unsafe { &*previous.0 };
            if filter.numFilterConditions == 0
                || filter.numFilterConditions > 2
                || filter.filterCondition.is_null()
            {
                return Err(io::Error::other("Existing ROUTE filter is invalid"));
            }
            let actual = unsafe {
                std::slice::from_raw_parts(
                    filter.filterCondition,
                    filter.numFilterConditions as usize,
                )
            };
            if !actual
                .iter()
                .any(|rule| conditions_match(rule, &conditions[0]))
            {
                return Err(io::Error::other(
                    "WFP is already registered for another ROUTE executable path",
                ));
            }
            check(unsafe { FwpmFilterDeleteByKey0(engine.0, &key) })?;
        }
        let filter = FWPM_FILTER0 {
            filterKey: key,
            displayData: FWPM_DISPLAY_DATA0 {
                name: name.as_mut_ptr(),
                description: null_mut(),
            },
            flags: FWPM_FILTER_FLAG_PERSISTENT | FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT,
            layerKey: layer(index),
            subLayerKey: SUBLAYER,
            numFilterConditions: conditions.len() as u32,
            filterCondition: conditions.as_mut_ptr(),
            action: FWPM_ACTION0 {
                r#type: FWP_ACTION_BLOCK,
                ..Default::default()
            },
            ..Default::default()
        };
        check(unsafe { FwpmFilterAdd0(engine.0, &filter, null_mut(), null_mut()) })?;
    }
    Ok(())
}

pub fn install(proxy: &Url) -> io::Result<()> {
    let address = endpoint(proxy)?;
    let app = app_id(&protected_path()?)?;
    let engine = Engine::open()?;
    check(unsafe { FwpmTransactionBegin0(engine.0, 0) })?;
    let result = install_rules(&engine, &app, address)
        .and_then(|()| check(unsafe { FwpmTransactionCommit0(engine.0) }));
    if result.is_err() {
        unsafe { FwpmTransactionAbort0(engine.0) };
    }
    result
}

fn same_guid(left: GUID, right: GUID) -> bool {
    left.data1 == right.data1
        && left.data2 == right.data2
        && left.data3 == right.data3
        && left.data4 == right.data4
}

fn conditions_match(actual: &FWPM_FILTER_CONDITION0, expected: &FWPM_FILTER_CONDITION0) -> bool {
    if !same_guid(actual.fieldKey, expected.fieldKey)
        || actual.matchType != expected.matchType
        || actual.conditionValue.r#type != expected.conditionValue.r#type
    {
        return false;
    }
    // WFP owns all pointed-to data until the containing filter is freed.
    unsafe {
        let actual_value = actual.conditionValue.Anonymous;
        let expected_value = expected.conditionValue.Anonymous;
        match expected.conditionValue.r#type {
            FWP_UINT8 => actual_value.uint8 == expected_value.uint8,
            FWP_UINT16 => actual_value.uint16 == expected_value.uint16,
            FWP_UINT32 => actual_value.uint32 == expected_value.uint32,
            FWP_BYTE_BLOB_TYPE => {
                let (Some(left), Some(right)) = (
                    actual_value.byteBlob.as_ref(),
                    expected_value.byteBlob.as_ref(),
                ) else {
                    return false;
                };
                left.size == right.size
                    && left.size != 0
                    && !left.data.is_null()
                    && !right.data.is_null()
                    && std::slice::from_raw_parts(left.data, left.size as usize)
                        == std::slice::from_raw_parts(right.data, right.size as usize)
            }
            _ => false,
        }
    }
}

pub fn verify(proxy: &Url) -> io::Result<()> {
    let address = endpoint(proxy)?;
    let app = app_id(&protected_path()?)?;
    let engine = Engine::open()?;
    for (index, expected) in blocked_conditions(app.0, *address.ip(), address.port())
        .iter()
        .enumerate()
    {
        let mut filter = null_mut();
        check(unsafe { FwpmFilterGetByKey0(engine.0, &KEYS[index], &mut filter) })?;
        let memory = WfpMemory(filter);
        let filter = unsafe { &*memory.0 };
        let flags = FWPM_FILTER_FLAG_PERSISTENT | FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT;
        if filter.flags & (flags | FWPM_FILTER_FLAG_DISABLED) != flags
            || filter.action.r#type != FWP_ACTION_BLOCK
            || !same_guid(filter.layerKey, layer(index))
            || !same_guid(filter.subLayerKey, SUBLAYER)
            || filter.numFilterConditions as usize != expected.len()
            || filter.filterCondition.is_null()
        {
            return Err(io::Error::other("ROUTE WFP filter has changed"));
        }
        let actual = unsafe { std::slice::from_raw_parts(filter.filterCondition, expected.len()) };
        if !expected
            .iter()
            .all(|wanted| actual.iter().any(|found| conditions_match(found, wanted)))
        {
            return Err(io::Error::other(
                "ROUTE WFP filter does not match the application or proxy",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::{TcpListener, TcpStream, UdpSocket},
        time::Duration,
    };

    #[test]
    fn wfp_kernel_enforces_proxy_endpoint() -> io::Result<()> {
        if std::env::var("ROUTE_TEST_WINDOWS_WFP").as_deref() != Ok("1") {
            return Ok(());
        }
        let engine = Engine::open()?;
        let image = std::env::current_exe()?;
        let app = app_id(&image)?;
        let allowed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let blocked = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let std::net::SocketAddr::V4(address) = allowed.local_addr()? else {
            unreachable!()
        };
        // Refuse to alter an existing installation when invoked outside a clean CI runner.
        for key in &KEYS {
            let mut existing = null_mut();
            let status = unsafe { FwpmFilterGetByKey0(engine.0, key, &mut existing) };
            if status == 0 {
                drop(WfpMemory(existing));
                return Err(io::Error::other("Existing ROUTE WFP installation"));
            }
            if status != FWP_E_FILTER_NOT_FOUND as u32 {
                check(status)?;
            }
        }
        check(unsafe { FwpmTransactionBegin0(engine.0, 0) })?;
        if let Err(error) = install_rules(&engine, &app, address)
            .and_then(|()| check(unsafe { FwpmTransactionCommit0(engine.0) }))
        {
            unsafe { FwpmTransactionAbort0(engine.0) };
            return Err(error);
        }
        struct RemoveFilters<'a>(&'a Engine);
        impl Drop for RemoveFilters<'_> {
            fn drop(&mut self) {
                for key in &KEYS {
                    unsafe { FwpmFilterDeleteByKey0(self.0.0, key) };
                }
            }
        }
        let _cleanup = RemoveFilters(&engine);
        let timeout = Duration::from_secs(2);
        TcpStream::connect_timeout(&address.into(), timeout)?;
        let result = TcpStream::connect_timeout(&blocked.local_addr()?, timeout);
        assert!(result.is_err_and(|error| error.raw_os_error() == Some(10013)));
        let udp_sink = UdpSocket::bind(address)?;
        udp_sink.set_read_timeout(Some(Duration::from_millis(350)))?;
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        // A successful UDP send can mean the kernel accepted the datagram for
        // processing. Check delivery at the receiver to detect a filter bypass.
        if let Err(error) = udp.send_to(b"probe", address) {
            assert_eq!(
                error.raw_os_error(),
                Some(10013),
                "unexpected UDP error: {error}"
            );
        } else {
            let result = udp_sink.recv_from(&mut [0; 8]);
            assert!(
                result.is_err_and(|error| matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                )),
                "UDP bypassed the proxy filter"
            );
        }
        let ipv6 = TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, 0))?;
        let result = TcpStream::connect_timeout(&ipv6.local_addr()?, timeout);
        assert!(result.is_err_and(|error| error.raw_os_error() == Some(10013)));
        Ok(())
    }
}
