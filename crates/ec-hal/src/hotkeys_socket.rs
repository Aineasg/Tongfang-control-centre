//! Reads the kernel's ACPI events over generic netlink, which any user may do.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const HEADER_LENGTH: usize = 16;
/// The netlink header and the generic netlink header after it.
const BOTH_HEADERS_LENGTH: usize = HEADER_LENGTH + 4;
const CONTROL_FAMILY: u16 = 0x10;
const GET_FAMILY: u8 = 3;
const REQUEST_FLAG: u16 = 1;
const FAMILY_NAME_ATTRIBUTE: u16 = 2;
const GROUPS_ATTRIBUTE: u16 = 7;
const GROUP_ID_ATTRIBUTE: u16 = 2;
const EVENT_FAMILY: &[u8] = b"acpi_event\0";
/// The kernel's `acpi_genl_event`: class[20], bus id[15], padding, type, data.
const EVENT_LENGTH: usize = 44;
const NUMBER_OFFSET: usize = 36;
const BUFFER_LENGTH: usize = 8192;

pub(crate) struct AcpiEvent {
    pub(crate) class: String,
    pub(crate) number: u32,
}

pub(crate) struct Link(OwnedFd);

impl Link {
    fn receive(&self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            // SAFETY: the buffer is ours and its true length is passed.
            let length = unsafe {
                libc::recv(self.0.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len(), 0)
            };
            if let Ok(length) = usize::try_from(length) {
                return Ok(length);
            }
            let error = io::Error::last_os_error();
            // A burst can overflow the socket; the lost events are only key presses.
            let retry = error.kind() == io::ErrorKind::Interrupted
                || error.raw_os_error() == Some(libc::ENOBUFS);
            if !retry {
                return Err(error);
            }
        }
    }

    fn send(&self, message: &[u8]) -> io::Result<()> {
        // SAFETY: the pointer and length describe `message`.
        let sent = unsafe {
            libc::send(self.0.as_raw_fd(), message.as_ptr().cast(), message.len(), 0)
        };
        if sent < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    fn join_group(&self, group: u32) -> io::Result<()> {
        // SAFETY: the option value is a u32 and its size is passed.
        let result = unsafe {
            libc::setsockopt(
                self.0.as_raw_fd(),
                libc::SOL_NETLINK,
                libc::NETLINK_ADD_MEMBERSHIP,
                std::ptr::from_ref(&group).cast(),
                size_of::<u32>() as libc::socklen_t,
            )
        };
        if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Waits for the next ACPI event.
    pub(crate) fn next_event(&self) -> io::Result<AcpiEvent> {
        let mut buffer = [0u8; BUFFER_LENGTH];
        loop {
            let length = self.receive(&mut buffer)?;
            if let Some(event) = parse_event(&buffer[..length]) {
                return Ok(event);
            }
        }
    }
}

/// A socket that receives every ACPI event.
pub(crate) fn open() -> io::Result<Link> {
    // SAFETY: a plain system call; the result is checked before it is owned.
    let raw = unsafe {
        libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_GENERIC)
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a new descriptor that nothing else owns.
    let link = Link(unsafe { OwnedFd::from_raw_fd(raw) });
    link.send(&group_request())?;
    let mut buffer = [0u8; BUFFER_LENGTH];
    let length = link.receive(&mut buffer)?;
    let group = parse_group(&buffer[..length])
        .ok_or_else(|| io::Error::other("the kernel offers no ACPI event group"))?;
    link.join_group(group)?;
    Ok(link)
}

fn group_request() -> Vec<u8> {
    let attribute_length = 4 + EVENT_FAMILY.len();
    let total = BOTH_HEADERS_LENGTH + attribute_length.next_multiple_of(4);
    let mut message = Vec::with_capacity(total);
    message.extend((total as u32).to_ne_bytes());
    message.extend(CONTROL_FAMILY.to_ne_bytes());
    message.extend(REQUEST_FLAG.to_ne_bytes());
    message.extend([0u8; 8]); // sequence and port: the kernel fills the port
    message.extend([GET_FAMILY, 1, 0, 0]);
    message.extend((attribute_length as u16).to_ne_bytes());
    message.extend(FAMILY_NAME_ATTRIBUTE.to_ne_bytes());
    message.extend(EVENT_FAMILY);
    message.resize(total, 0);
    message
}

/// The attribute of this kind, if the list holds one.
fn attribute(mut data: &[u8], wanted: u16) -> Option<&[u8]> {
    while data.len() >= 4 {
        let length = usize::from(u16::from_ne_bytes([data[0], data[1]]));
        let kind = u16::from_ne_bytes([data[2], data[3]]) & 0x3FFF;
        if length < 4 || length > data.len() {
            return None;
        }
        if kind == wanted {
            return Some(&data[4..length]);
        }
        data = &data[length.next_multiple_of(4).min(data.len())..];
    }
    None
}

fn parse_group(message: &[u8]) -> Option<u32> {
    let groups = attribute(message.get(BOTH_HEADERS_LENGTH..)?, GROUPS_ATTRIBUTE)?;
    // The groups are numbered from 1; the event family has one.
    let first = attribute(groups, 1)?;
    let id = attribute(first, GROUP_ID_ATTRIBUTE)?;
    Some(u32::from_ne_bytes(id.try_into().ok()?))
}

fn parse_event(message: &[u8]) -> Option<AcpiEvent> {
    let data = attribute(message.get(BOTH_HEADERS_LENGTH..)?, 1)?;
    if data.len() < EVENT_LENGTH {
        return None;
    }
    let class = data[..20].split(|byte| *byte == 0).next()?;
    let number = data[NUMBER_OFFSET..NUMBER_OFFSET + 4].try_into().ok()?;
    Some(AcpiEvent {
        class: String::from_utf8_lossy(class).into_owned(),
        number: u32::from_ne_bytes(number),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(kind: u16, data: &[u8]) -> Vec<u8> {
        let mut out = ((4 + data.len()) as u16).to_ne_bytes().to_vec();
        out.extend(kind.to_ne_bytes());
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
        out
    }

    #[test]
    fn an_event_gives_its_class_and_number() {
        let mut data = [0u8; EVENT_LENGTH];
        data[..3].copy_from_slice(b"wmi");
        data[NUMBER_OFFSET..NUMBER_OFFSET + 4].copy_from_slice(&0xD2u32.to_ne_bytes());
        let mut message = vec![0u8; BOTH_HEADERS_LENGTH];
        message.extend(wrapped(1, &data));
        let event = parse_event(&message).expect("an event");
        assert_eq!((event.class.as_str(), event.number), ("wmi", 0xD2));
        assert!(parse_event(&message[..30]).is_none());
    }

    #[test]
    fn the_group_number_is_found_among_the_family_details() {
        let group = wrapped(1, &wrapped(GROUP_ID_ATTRIBUTE, &7u32.to_ne_bytes()));
        let mut message = vec![0u8; BOTH_HEADERS_LENGTH];
        message.extend(wrapped(1, b"x\0"));
        message.extend(wrapped(GROUPS_ATTRIBUTE, &group));
        assert_eq!(parse_group(&message), Some(7));
    }

    #[test]
    fn the_real_kernel_lets_this_user_listen() {
        open().expect("subscribe to ACPI events");
    }
}
