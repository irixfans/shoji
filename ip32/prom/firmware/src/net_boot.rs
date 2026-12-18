//! Loading a program over the network: the `tftp(...)` device with its BOOTP exchange, the TFTP
//! read-only file transfer and the reader for tape directory (tpd) files. A request names the
//! server and file as `host:file` or `host:file(member)`; BOOTP finds the addresses unless
//! `netaddr` and `srvaddr` are set. Each controller has one TFTP record.

use crate::net_boot_regs::*;
use crate::net_stack_regs::*;
use crate::net_sys::{self as sys, r16, r32, r8, w16, w32, w8};
use crate::rt::Global;

// Stock addresses of the messages: the open at 0x810505c0 to 0x81050aac, the rest from 0x81050ad0.
const NAME_TFTP: &[u8] = b"tftp\0";
const FMT_OPEN: &[u8] = b"bootpopen: ctlr %d, file %s\n\0";
const FMT_CONTROLLER: &[u8] = b"controller number too large: %d\n\0";
const MSG_PARENTHESIS: &[u8] = b"Unmatched parenthesis in file name\n\0";
const FMT_HOST_LONG: &[u8] = b"host name too long: %s\n\0";
const FMT_FILE_LONG: &[u8] = b"file name too long: %s\n\0";
const FMT_OPEN_NAMES: &[u8] = b"bootpopen: host %s, file %s %s %s\n\0";
const TEXT_NULL: &[u8] = b"<NULL>\0";
const TEXT_MEMBER: &[u8] = b", member \0";
const TEXT_EMPTY: &[u8] = b"\0";
const NAME_NETADDR: &[u8] = b"netaddr\0";
const FMT_THREE_STRINGS: &[u8] = b"%s%s%s\0";
const TEXT_DEFAULT_WARNING: &[u8] = b"Warning: 'netaddr' is set to the default address \0";
/// The address `netaddr` has before anyone sets it (stock 0x810558c0).
const DEFAULT_NETADDR: &[u8] = b"192.0.2.1\0";
const TEXT_SETENV_HINT: &[u8] = b".\nUse 'setenv' to reset it to an Internet address on your network.\n\0";
const MSG_BAD_NETADDR: &[u8] = b"$netaddr is not a valid Internet address\n\0";
const MSG_NO_INTERFACE_ADDRESS: &[u8] = b"Unable to set interface address\n\0";
const NAME_SRVADDR: &[u8] = b"srvaddr\0";
const MSG_NO_SRVADDR: &[u8] = b"$srvaddr not set\n\0";
const MSG_BAD_SRVADDR: &[u8] = b"$srvaddr not valid\n\0";
const NAME_GATEADDR: &[u8] = b"gateaddr\0";
const MSG_BAD_GATEADDR: &[u8] = b"$gateaddr not valid\n\0";
const MSG_SKIPPING_BOOTP: &[u8] = b"skipping BOOTP ...\n\0";
const MSG_BIND_FAILED: &[u8] = b"bootp bind failed\n\0";
const FMT_SEND_BOOTP: &[u8] = b"send BOOTP request: ciaddr %s, chaddr %s\n\0";
const FMT_NO_SERVER: &[u8] = b"No server for %s.  \nYour netaddr \0";
const MSG_MAY_BE_SET: &[u8] = b"environment variable may be set \0";
const MSG_INCORRECTLY: &[u8] = b"incorrectly, or\nthe net may be too \0";
const MSG_BUSY: &[u8] = b"busy for a connection to be made.\n\0";
const FMT_REPLY_FROM: &[u8] = b"BOOTP reply from %s(%s): file %s, \0";
const FMT_MYIADDR: &[u8] = b"myiaddr %s, \0";
const FMT_GIADDR: &[u8] = b"giaddr %s\n\0";
const FMT_SETTING_NETADDR: &[u8] = b"Setting $netaddr to %s (from server %s)\n\0";
const NAME_DLSERVER: &[u8] = b"dlserver\0";
const FMT_DLSERVER: &[u8] = b"dlserver = %s\n\0";
const NAME_DLGATE: &[u8] = b"dlgate\0";
const FMT_DLGATE: &[u8] = b"dlgate = %s\n\0";
const FMT_FILE_NOT_FOUND: &[u8] = b"File %s not found on server %s\n\0";
const MSG_CONNECT_FAILS: &[u8] = b"bootpopen: tftp connect fails\n\0";
const FMT_OBTAINING: &[u8] = b"Obtaining %s from server %s\n\0";
const FMT_AFTER_CONNECT: &[u8] = b"after connect: tftp count %d, offset %d\n\0";
const FMT_FORMAT_NOT_VALID: &[u8] = b"Remote file %s%s%s format not valid: %s\n\0";
const TEXT_COLON: &[u8] = b":\0";
const TEXT_NOT_TPD: &[u8] = b"first block is not a tape directory\0";
const FMT_NOT_IN_DIRECTORY: &[u8] = b"File %s not found in %s%s%s, directory contains:\n\0";
const FMT_OBTAINING_MEMBER: &[u8] = b"Obtaining %s(%s) from server %s\n\0";
const FMT_READ: &[u8] = b"bootpread: ctlr %d, buf %x, count %d\n\0";
const FMT_EOF_SEEK: &[u8] = b"EOF on seek in TPD file at offset %d, chars %u\n\0";
const FMT_BACKWARD_SEEK: &[u8] = b"Backward seek to %u (current offset is %d)\n\0";
const FMT_CLOSE: &[u8] = b"bootpclose: ctlr %d\n\0";
const MSG_BOOTP_TIMEOUT: &[u8] = b"BOOTP timeout\n\0";
const FMT_SHORT: &[u8] = b"bootp: msg too short (%d)\n\0";
const FMT_NOT_REPLY: &[u8] = b"bootp: not BOOTP reply (%d)\n\0";
const FMT_WRONG_XID: &[u8] = b"bootp: wrong TXID (got %u, expected %d)\n\0";
const FMT_WRONG_ETHER: &[u8] = b"bootp: wrong ether address (%s)\n\0";
const TEXT_OCTET: &[u8] = b"octet\0";
const FMT_RRQ: &[u8] = b"TFTP: RRQ for file %s to %s\n\0";
const MSG_BIND_FAILS: &[u8] = b"tftp bind failed\n\0";
const MSG_NO_RESPONSE: &[u8] = b"TFTP: no response from server\n\0";
const MSG_NO_CONNECTION: &[u8] = b"tftpread: internal error, no connection\n\0";
const FMT_WAITING: &[u8] = b"TFTP: waiting for blk %d\n\0";
const MSG_GIVING_UP: &[u8] = b"Server timeout ... Giving up.\n\0";
const MSG_TFTP_TIMEOUT: &[u8] = b"TFTP timeout\n\0";
const FMT_SHORT_PACKET: &[u8] = b"tftprecv: short packet (len %d)\n\0";
const FMT_WRONG_PORT: &[u8] = b"tftprecv: pkt from server port %u, not %d\n\0";
const FMT_WRONG_SERVER: &[u8] = b"tftprecv: pkt from wrong server (%s)\n\0";
const FMT_BAD_OPCODE: &[u8] = b"tftprecv: invalid TFTP opcode 0x%x\n\0";
const FMT_TFTP_ERROR: &[u8] = b"\nTFTP error: %s (code %d)\n\0";
const TEXT_BUSY: &[u8] = b"Device or resource busy\0";
const FMT_SERVER_CHANGED: &[u8] = b"TFTP server address changed to: %s\0";
const FMT_WRONG_BLOCK: &[u8] = b"tftprecv: got blk %u, expect %d\n\0";
const FMT_GOT_BLOCK: &[u8] = b"tftprecv: got blk nbr %d, %d bytes\n\0";
const FMT_BOGUS_ACK: &[u8] = b"tftpack: called for bogus block %d\n\0";
const FMT_SEND_ACK: &[u8] = b"TFTP send ACK for blk %d\n\0";
const MSG_ABORT: &[u8] = b"tftpabort: TFTP send ERROR packet\n\0";
const FMT_RAND: &[u8] = b"get_rand returns %d\n\0";
const MSG_SWAPPED_TPD: &[u8] = b"Tape is swapped tpd format.\n\0";
const FMT_TPD_ENTRY: &[u8] = b"\t%s\t%d bytes @ block %d\n\0";
const TEXT_SLASH: &[u8] = b"/\0";

/// The TFTP records, one per controller.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static RECORDS: Global<[u32; 48]> = Global::new([0; 48]);
/// The last transaction number BOOTP and TFTP used (0 until the first).
pub static TRANSACTION: Global<u32> = Global::new(0);
/// Where the timeout signal returns to during a BOOTP or TFTP wait.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static WAIT_JUMP: Global<[u32; 13]> = Global::new([0; 13]);

fn records() -> u32 {
    sys::addr_of(&RECORDS)
}

/// The record of the controller the entry is open on.
fn record(entry: u32) -> u32 {
    records().wrapping_add(r32(entry + E_UNIT).wrapping_mul(REC_SIZE))
}

fn s16(a: u32) -> i32 {
    r16(a) as u16 as i16 as i32
}

/// Send the entry's request through the device.
fn driver(fsop: u32) -> u32 {
    sys::call2(r32(fsop + FS_DRIVER), r32(fsop + FS_COMPONENT), r32(fsop + FS_ENTRY))
}

/// Ask the device to do `op` on `count` bytes at `buffer`.
fn device_io(fsop: u32, op: u32, buffer: u32, count: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    w32(entry + E_BUFFER, buffer);
    w32(entry + E_COUNT, count);
    w32(entry + E_OP, op);
    driver(fsop)
}

/// A control request of the device: bind a port or set the interface address.
fn device_control(fsop: u32, command: u32, argument: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    w32(entry + E_OP, DEV_OP_CONTROL);
    w32(entry + DEV_CMD, command);
    w32(entry + DEV_ARG, argument);
    driver(fsop)
}

/// Clear the TFTP records and give each the block number -1.
pub fn tftp_helper() {
    sys::memset_zero(records(), REC_SIZE * REC_COUNT);
    for i in 0..REC_COUNT {
        w32(records() + i * REC_SIZE + R_BLOCK, u32::MAX);
    }
}

/// Set up the records and enter the `tftp` device name.
pub extern "C" fn tftp_init() {
    tftp_helper();
    sys::register_device_name(sys::code_addr1(tftp_dispatch), sys::static_addr(NAME_TFTP), 0x10);
}

/// The filesystem driver of the `tftp` device: open, close and read, the status and file
/// information requests, and errors for the rest.
pub extern "C" fn tftp_dispatch(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    if r32(entry + E_POSITION_HIGH) != 0 {
        w32(entry + E_ERROR, EINVAL);
        return r32(r32(fsop + FS_ENTRY) + E_ERROR);
    }
    match r32(fsop + FS_OP) {
        FS_OP_PROBE => {
            if r32(r32(fsop + FS_COMPONENT) + COMPONENT_TYPE) == TYPE_NETWORK { 0 } else { EINVAL }
        }
        FS_OP_OPEN => bootpopen(fsop),
        FS_OP_CLOSE => bootpclose(fsop),
        FS_OP_READ => bootpread(fsop),
        FS_OP_WRITE => fail(entry, EROFS),
        FS_OP_DIRECTORY_ENTRY => fail(entry, EBADF),
        FS_OP_READ_STATUS => read_status(fsop),
        FS_OP_FILE_INFORMATION => file_information(fsop),
        _ => fail(entry, ENXIO),
    }
}

/// Set the entry's error and give it back.
fn fail(entry: u32, code: u32) -> u32 {
    w32(entry + E_ERROR, code);
    code
}

/// Copy the destination record to its copy.
fn copy_destination(private: u32) {
    w32(private + P_DEST_COPY, r32(private + P_DEST_FAMILY));
    w32(private + P_DEST_COPY_ADDR, r32(private + P_DEST_ADDR));
    w32(private + P_DEST_COPY_PAD_B, r32(private + P_DEST_PAD_B));
    w32(private + P_DEST_COPY_PAD_A, r32(private + P_DEST_PAD_A));
}

/// Aim the next datagram at `address`, port `port` (family 2), and remember it as the default.
fn set_destination(private: u32, address: u32, port: u32) {
    w16(private + P_DEST_FAMILY, 2);
    w32(private + P_DEST_ADDR, address);
    w16(private + P_DEST_PORT, port);
    copy_destination(private);
}

/// The text `s` if `p` is not zero, else `other`.
fn text_or(p: u32, other: &'static [u8]) -> u32 {
    if p != 0 { p } else { sys::static_addr(other) }
}

/// Open the file: split the name, find our address and the server's (by BOOTP when they are not
/// in the environment), start the TFTP transfer and, for a member of a tape directory, find it.
pub fn bootpopen(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let path = r32(fsop + FS_PATH);
    w32(fsop + FS_BUFFER, 0);
    let code = match sys::with_stack_words::<0x120, Result<(), u32>>(|frame| open_file(fsop, entry, path, frame)) {
        Ok(()) => return 0,
        Err(code) => code,
    };
    let buffer = r32(fsop + FS_BUFFER);
    if buffer != 0 {
        sys::free_io_buffer(buffer);
        w32(fsop + FS_BUFFER, 0);
    }
    let entry = r32(fsop + FS_ENTRY);
    w32(entry + E_ERROR, if code != 0 { code } else { EINVAL });
    r32(r32(fsop + FS_ENTRY) + E_ERROR)
}

/// What `bootpopen` does between its entry and exit; an error is the code to report, 0 for the
/// generic one.
fn open_file(fsop: u32, entry: u32, path: u32, frame: u32) -> Result<(), u32> {
    // The frame holds the BOOTP reply, the request, a copy of the name, and two addresses.
    let reply = frame;
    let request = frame + 0x130;
    let name = frame + 0x260;
    let netaddr = frame + 0x460;
    let srvaddr = frame + 0x464;
    let mode = r32(entry + E_MODE);
    let unit = r32(entry + E_UNIT);
    if sys::env_debug() != 0 {
        sys::printf(FMT_OPEN, &[unit, path]);
    }
    if (unit as i32) >= REC_COUNT as i32 {
        sys::printf(FMT_CONTROLLER, &[unit]);
        return Err(0);
    }
    let rec = record(entry);
    w32(rec + R_BLOCK, u32::MAX);
    w32(rec + R_MEMBER_BLOCK, 0);
    if mode & MODE_WRITE != 0 {
        return Err(EROFS);
    }
    if mode & MODE_DIRECTORY != 0 {
        return Err(EINVAL);
    }
    if sys::strlen(path) >= PATH_LIMIT {
        return Err(ENAMETOOLONG);
    }
    sys::strcpy(name, path);
    // host:file(member)
    let colon = sys::strchr(name, u32::from(b':'));
    let (host, file) = if colon == 0 {
        (0, name)
    } else {
        w8(colon, 0);
        (name, colon + 1)
    };
    let mut member = sys::strchr(file, u32::from(b'('));
    if member != 0 {
        let close = sys::strchr(member, u32::from(b')'));
        if close == 0 {
            sys::printf(MSG_PARENTHESIS, &[]);
            return Err(0);
        }
        w8(member, 0);
        member += 1;
        w8(close, 0);
    }
    if host != 0 && sys::strlen(host) >= HOST_NAME_LIMIT {
        sys::printf(FMT_HOST_LONG, &[host]);
        return Err(0);
    }
    if sys::strlen(file) >= FILE_NAME_LIMIT {
        sys::printf(FMT_FILE_LONG, &[file]);
        return Err(0);
    }
    if sys::env_debug() != 0 {
        let marker = if member != 0 { TEXT_MEMBER } else { TEXT_EMPTY };
        sys::printf(FMT_OPEN_NAMES, &[text_or(host, TEXT_NULL), file, sys::static_addr(marker), text_or(member, TEXT_EMPTY)]);
    }
    w32(netaddr, 0);
    let private = || r32(entry + E_PRIVATE);
    let mut skip_bootp = false;
    let address = sys::getenv(NAME_NETADDR);
    if address != 0 && r8(address) != 0 {
        sys::inet_addr(netaddr, address);
        if sys::strcmp(address, sys::static_addr(DEFAULT_NETADDR)) == 0 {
            sys::printf(
                FMT_THREE_STRINGS,
                &[sys::static_addr(TEXT_DEFAULT_WARNING), sys::static_addr(DEFAULT_NETADDR), sys::static_addr(TEXT_SETENV_HINT)],
            );
        }
        if r32(netaddr) == u32::MAX {
            sys::printf(MSG_BAD_NETADDR, &[]);
            return Err(EADDRNOTAVAIL);
        }
        if (device_control(fsop, IOCTL_SET_ADDRESS, netaddr) as i32) < 0 {
            sys::printf(MSG_NO_INTERFACE_ADDRESS, &[]);
            return Err(0);
        }
        let server = sys::getenv(NAME_SRVADDR);
        if server == 0 || r8(server) == 0 {
            if sys::env_debug() != 0 {
                sys::printf(MSG_NO_SRVADDR, &[]);
            }
        } else {
            sys::inet_addr(srvaddr, server);
            if r32(srvaddr) == u32::MAX {
                if sys::env_debug() != 0 {
                    sys::printf(MSG_BAD_SRVADDR, &[]);
                }
            } else {
                set_destination(private(), r32(srvaddr), 0);
                let gateway = sys::getenv(NAME_GATEADDR);
                let mut gateway_ok = true;
                if gateway != 0 && r8(gateway) != 0 {
                    sys::inet_addr(srvaddr, gateway);
                    if r32(srvaddr) == u32::MAX {
                        if sys::env_debug() != 0 {
                            sys::printf(MSG_BAD_GATEADDR, &[]);
                        }
                        gateway_ok = false;
                    } else {
                        w32(private() + P_DEST_COPY_ADDR, r32(srvaddr));
                    }
                }
                if gateway_ok {
                    if sys::env_debug() != 0 {
                        sys::printf(MSG_SKIPPING_BOOTP, &[]);
                    }
                    sys::strcpy(private() + P_NAME, file);
                    sys::strcpy(reply + B_SNAME, sys::getenv(NAME_SRVADDR));
                    skip_bootp = true;
                }
            }
        }
    }
    if !skip_bootp {
        bootp_find_server(fsop, entry, reply, request, host, file, path, netaddr)?;
    }
    if (tftp_open(fsop) as i32) < 0 {
        if sys::env_debug() != 0 {
            sys::printf(MSG_CONNECT_FAILS, &[]);
        }
        return Err(0);
    }
    if sys::env_verbose() != 0 && member == 0 {
        sys::printf(FMT_OBTAINING, &[file, reply + B_SNAME]);
    }
    if member == 0 {
        return Ok(());
    }
    if sys::env_debug() != 0 {
        sys::printf(FMT_AFTER_CONNECT, &[r32(rec + R_LEFT), r32(rec + R_POSITION)]);
    }
    let block = r32(rec + R_DATA) + r32(rec + R_POSITION);
    if tpd_valid(block) == 0 {
        sys::printf(
            FMT_FORMAT_NOT_VALID,
            &[text_or(host, TEXT_EMPTY), sys::static_addr(if host != 0 { TEXT_COLON } else { TEXT_EMPTY }), file, sys::static_addr(TEXT_NOT_TPD)],
        );
        return Err(0);
    }
    if tpd_find(member, block, rec + R_MEMBER) == 0 {
        sys::printf(
            FMT_NOT_IN_DIRECTORY,
            &[member, text_or(host, TEXT_EMPTY), sys::static_addr(if host != 0 { TEXT_COLON } else { TEXT_EMPTY }), file],
        );
        tpd_list(block);
        return Err(0);
    }
    if sys::env_verbose() != 0 {
        sys::printf(FMT_OBTAINING_MEMBER, &[file, member, reply + B_SNAME]);
    }
    Ok(())
}

/// Find the server and our address by BOOTP (broadcast on port 67), set the interface address
/// to the one it offers and record the server's and the gateway's in the environment.
#[allow(clippy::too_many_arguments)]
fn bootp_find_server(fsop: u32, entry: u32, reply: u32, request: u32, host: u32, file: u32, path: u32, netaddr: u32) -> Result<(), u32> {
    let private = || r32(entry + E_PRIVATE);
    w16(private() + P_DEST_FAMILY, 2);
    w32(private() + P_DEST_ADDR, u32::MAX);
    w16(private() + P_DEST_PORT, BOOTP_SERVER_PORT);
    copy_destination(private());
    if (device_control(fsop, IOCTL_BIND_PORT, BOOTP_CLIENT_PORT) as i32) < 0 {
        sys::printf(MSG_BIND_FAILED, &[]);
        return Err(0);
    }
    bootp_build(fsop, request, host, file, r32(netaddr));
    if r32(request + B_CIADDR) == 0 {
        let iface = r32(private() + P_IFACE);
        w16(iface + IF_FLAGS, r16(iface + IF_FLAGS) | IF_FLAG_PROMISCUOUS);
    }
    if sys::env_debug() != 0 {
        let ciaddr = sys::inet_ntoa(r32(request + B_CIADDR));
        let chaddr = sys::format_mac(request + B_CHADDR);
        sys::printf(FMT_SEND_BOOTP, &[ciaddr, chaddr]);
    }
    if (bootp_exchange(fsop, request, reply) as i32) < 0 {
        if sys::env_verbose() != 0 {
            sys::printf(FMT_NO_SERVER, &[path]);
            sys::printf(MSG_MAY_BE_SET, &[]);
            sys::printf(MSG_INCORRECTLY, &[]);
            sys::printf(MSG_BUSY, &[]);
        }
        let socket = s16(private() + P_SOCKET);
        if socket > 0 {
            sys::free_socket(socket as u32);
        }
        return Err(ENOSERVER);
    }
    let (yiaddr, siaddr, giaddr) = (r32(reply + B_YIADDR), r32(reply + B_SIADDR), r32(reply + B_GIADDR));
    if sys::env_debug() != 0 {
        let from = sys::inet_ntoa(siaddr);
        sys::printf(FMT_REPLY_FROM, &[reply + B_SNAME, from, reply + B_FILE]);
    }
    if sys::env_debug() != 0 {
        sys::printf(FMT_MYIADDR, &[sys::inet_ntoa(yiaddr)]);
    }
    if sys::env_debug() != 0 {
        sys::printf(FMT_GIADDR, &[sys::inet_ntoa(giaddr)]);
    }
    if yiaddr != 0 {
        if (device_control(fsop, IOCTL_SET_ADDRESS, reply + B_YIADDR) as i32) < 0 {
            sys::printf(MSG_NO_INTERFACE_ADDRESS, &[]);
            return Err(0);
        }
        sys::printf(FMT_SETTING_NETADDR, &[sys::inet_ntoa(yiaddr), reply + B_SNAME]);
        sys::set_environment_variable(sys::static_addr(NAME_NETADDR), sys::inet_ntoa(yiaddr));
        let iface = r32(private() + P_IFACE);
        w16(iface + IF_FLAGS, r16(iface + IF_FLAGS) & !IF_FLAG_PROMISCUOUS);
    }
    if siaddr != 0 {
        sys::strtab_set(sys::static_addr(NAME_DLSERVER), sys::inet_ntoa(siaddr));
        if sys::env_debug() != 0 {
            sys::printf(FMT_DLSERVER, &[sys::inet_ntoa(siaddr)]);
        }
    }
    if giaddr != 0 {
        sys::strtab_set(sys::static_addr(NAME_DLGATE), sys::inet_ntoa(giaddr));
        if sys::env_debug() != 0 {
            sys::printf(FMT_DLGATE, &[sys::inet_ntoa(giaddr)]);
        }
    }
    set_destination(private(), siaddr, 0);
    if giaddr != 0 {
        w32(private() + P_DEST_COPY_ADDR, giaddr);
    }
    if sys::strlen(reply + B_FILE) == 0 {
        if sys::env_verbose() != 0 {
            sys::printf(FMT_FILE_NOT_FOUND, &[file, host]);
        }
        return Err(ENOENT);
    }
    sys::strcpy(private() + P_NAME, reply + B_FILE);
    Ok(())
}

/// The reader behind a `read`: copy up to the entry's count from the position the entry names,
/// reading further blocks from the server as needed. A position behind the current one is an
/// error (the transfer cannot go back). Past the end of a tape directory member it reads 0.
pub fn bootpread(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    let mut want = r32(entry + E_COUNT);
    let mut buffer = r32(entry + E_BUFFER);
    if sys::env_debug() != 0 {
        sys::printf(FMT_READ, &[r32(entry + E_UNIT), buffer, want]);
    }
    if sys::env_verbose() != 0 {
        sys::progress_spinner_start(SPINNER_INTERVAL);
    }
    let target = r32(entry + E_POSITION_LOW);
    let mut position = file_position(rec);
    if (position as i32) < target as i32 {
        while (position as i32) < r32(r32(fsop + FS_ENTRY) + E_POSITION_LOW) as i32 {
            if r32(rec + R_MEMBER_BLOCK) != 0 && (position as i32) >= r32(rec + R_MEMBER_SIZE) as i32 {
                if sys::env_debug() != 0 {
                    sys::printf(FMT_EOF_SEEK, &[position, r32(rec + R_MEMBER_SIZE)]);
                }
                w32(r32(fsop + FS_ENTRY) + E_COUNT, 0);
                spinner_done();
                return 0;
            }
            let left = r32(rec + R_LEFT) as i32;
            if left > 0 {
                let skip = (target.wrapping_sub(position) as i32).min(left) as u32;
                w32(rec + R_POSITION, r32(rec + R_POSITION).wrapping_add(skip));
                w32(rec + R_LEFT, (left as u32).wrapping_sub(skip));
                position = position.wrapping_add(skip);
            } else {
                let got = tftpread(fsop) as i32;
                if got <= 0 {
                    w32(r32(fsop + FS_ENTRY) + E_COUNT, got as u32);
                    spinner_done();
                    return 0;
                }
            }
        }
    } else if (target as i32) < position as i32 {
        if sys::env_debug() != 0 {
            sys::printf(FMT_BACKWARD_SEEK, &[target, position]);
        }
        w32(entry + E_COUNT, 0);
        spinner_done();
        return EIO;
    }
    if r32(rec + R_MEMBER_BLOCK) != 0 {
        let left_in_member = r32(rec + R_MEMBER_SIZE).wrapping_sub(position);
        if want >= left_in_member {
            want = left_in_member;
        }
    }
    let total = want;
    while (want as i32) > 0 {
        let left = r32(rec + R_LEFT) as i32;
        if left > 0 {
            let n = if (want as i32) < left { want } else { left as u32 };
            sys::memmove(r32(rec + R_DATA) + r32(rec + R_POSITION), buffer, n);
            want = want.wrapping_sub(n);
            w32(rec + R_POSITION, r32(rec + R_POSITION).wrapping_add(n));
            w32(rec + R_LEFT, (left as u32).wrapping_sub(n));
            buffer = buffer.wrapping_add(n);
            let e = r32(fsop + FS_ENTRY);
            w32(e + E_POSITION_LOW, r32(e + E_POSITION_LOW).wrapping_add(n));
        } else if tftpread(fsop) as i32 <= 0 {
            break;
        }
    }
    w32(r32(fsop + FS_ENTRY) + E_COUNT, total.wrapping_sub(want));
    spinner_done();
    0
}

fn spinner_done() {
    if sys::env_verbose() != 0 {
        sys::progress_spinner_clear();
    }
}

/// The offset in the file of the data at the record's read position: the blocks received past
/// the member's first, 512 bytes each, less the block in hand.
fn file_position(rec: u32) -> u32 {
    r32(rec + R_BLOCK)
        .wrapping_sub(r32(rec + R_MEMBER_BLOCK))
        .wrapping_shl(9)
        .wrapping_add(r32(rec + R_POSITION))
        .wrapping_sub(0x200)
}

/// Close: stop the timeout, free the packet buffer and, if the transfer is not finished, tell
/// the server to stop.
pub fn bootpclose(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    if sys::env_debug() != 0 {
        sys::printf(FMT_CLOSE, &[r32(entry + E_UNIT)]);
    }
    sys::timeout_arm(0);
    let buffer = r32(fsop + FS_BUFFER);
    if buffer != 0 {
        sys::free_io_buffer(buffer);
        w32(fsop + FS_BUFFER, 0);
    }
    if (r32(rec + R_BLOCK) as i32) > 0 && r32(rec + R_DONE) == 0 {
        tftpabort(fsop);
    }
    0
}

/// Build the BOOTP request in `pkt`: a request on Ethernet, a transaction number, our hardware
/// address, and the server and file names when given.
pub fn bootp_build(fsop: u32, pkt: u32, server: u32, file: u32, ciaddr: u32) {
    sys::memset_zero(pkt, BOOTP_BYTES);
    w8(pkt + B_OP, BOOTP_REQUEST);
    w8(pkt + B_HTYPE, 1);
    w8(pkt + B_HLEN, 6);
    let xid = get_rand(0x400, 0xffff);
    *TRANSACTION.get() = xid;
    w32(pkt + B_XID, xid);
    w16(pkt + B_SECS, BOOTP_SECS_STEP);
    w32(pkt + B_CIADDR, ciaddr);
    let iface = r32(r32(r32(fsop + FS_ENTRY) + E_PRIVATE) + P_IFACE);
    sys::memmove(iface + IF_MAC, pkt + B_CHADDR, 6);
    if server != 0 {
        sys::strcpy(pkt + B_SNAME, server);
    }
    if file != 0 {
        sys::strcpy(pkt + B_FILE, file);
    }
    w8(pkt + B_VENDOR_BYTE, 0);
}

/// The signal handler of the BOOTP and TFTP waits.
pub extern "C-unwind" fn wait_timeout() {
    sys::longjmp(&WAIT_JUMP, 1)
}

/// Send the request and wait for an acceptable reply in `reply`, five seconds at a time, adding
/// five to the request's seconds field after each timeout. -1 after eight tries.
pub fn bootp_exchange(fsop: u32, pkt: u32, reply: u32) -> u32 {
    let old_handler = sys::signal_set_handler(SIGNAL_TIMEOUT, sys::code_addr(wait_timeout));
    let old_timeout = sys::timeout_arm(0);
    let mut tries = 0i32;
    let mut timed_out = false;
    loop {
        if timed_out {
            if sys::env_debug() != 0 {
                sys::printf(MSG_BOOTP_TIMEOUT, &[]);
            }
            w16(pkt + B_SECS, r16(pkt + B_SECS) + BOOTP_SECS_STEP);
        }
        tries = core::hint::black_box(tries) + 1;
        if tries >= BOOTP_TRIES {
            wait_done(old_handler, old_timeout);
            return u32::MAX;
        }
        if sys::jump_guard(&WAIT_JUMP, || {
            device_io(fsop, DEV_OP_WRITE, pkt, BOOTP_BYTES);
            sys::timeout_arm(BOOTP_WAIT_SECONDS);
            loop {
                device_io_count(fsop, reply, BOOTP_BYTES);
                let got = read_packet(fsop);
                if bootp_accept(fsop, reply, got) != 0 {
                    break;
                }
            }
        }) {
            wait_done(old_handler, old_timeout);
            return 0;
        }
        timed_out = true;
    }
}

/// Cancel the timeout, put the old handler and timeout back.
fn wait_done(old_handler: u32, old_timeout: u32) {
    sys::timeout_arm(0);
    sys::signal_set_handler(SIGNAL_TIMEOUT, old_handler);
    sys::timeout_arm(old_timeout);
}

/// Set the entry up to read `count` bytes into `buffer`.
fn device_io_count(fsop: u32, buffer: u32, count: u32) {
    let entry = r32(fsop + FS_ENTRY);
    w32(entry + E_BUFFER, buffer);
    w32(entry + E_COUNT, count);
}

/// Read until the device gives a packet: poll, ask for it, and take its length.
fn read_packet(fsop: u32) -> i32 {
    loop {
        sys::idle_poll();
        let entry = r32(fsop + FS_ENTRY);
        w32(entry + E_OP, DEV_OP_READ);
        let got = if driver(fsop) == 0 { r32(r32(fsop + FS_ENTRY) + E_COUNT) as i32 } else { -1 };
        if got > 0 {
            return got;
        }
    }
}

/// Whether the packet is the reply to our request: long enough, a reply, our transaction number
/// and our hardware address.
pub fn bootp_accept(fsop: u32, pkt: u32, len: i32) -> u32 {
    if (len as u32) < BOOTP_BYTES {
        if sys::env_debug() != 0 {
            sys::printf(FMT_SHORT, &[len as u32]);
        }
        return 0;
    }
    if r8(pkt + B_OP) != BOOTP_REPLY {
        if sys::env_debug() != 0 {
            sys::printf(FMT_NOT_REPLY, &[r8(pkt + B_OP)]);
        }
        return 0;
    }
    if *TRANSACTION.get() != r32(pkt + B_XID) {
        if sys::env_debug() != 0 {
            sys::printf(FMT_WRONG_XID, &[r32(pkt + B_XID), *TRANSACTION.get()]);
        }
        return 0;
    }
    let iface = r32(r32(r32(fsop + FS_ENTRY) + E_PRIVATE) + P_IFACE);
    if sys::memcmp(pkt + B_CHADDR, iface + IF_MAC, 6) != 0 {
        if sys::env_debug() != 0 {
            sys::printf(FMT_WRONG_ETHER, &[sys::format_mac(pkt + B_CHADDR)]);
        }
        return 0;
    }
    1
}

/// Ask the server for the file: a read request from a new port, repeated until the first block
/// arrives or five tries have been made. 0 when connected, -1 on failure.
pub fn tftp_open(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    let buffer = sys::alloc_io_buffers();
    w32(fsop + FS_BUFFER, buffer);
    w32(rec + R_LEFT, 0);
    w32(rec + R_POSITION, 0);
    w32(rec + R_DONE, 0);
    w32(rec + R_DATA, r32(fsop + FS_BUFFER));
    sys::with_stack_words::<0x40, u32>(|request| {
        // The request: opcode, the file name, a zero, "octet" and a zero.
        w16(request, TFTP_RRQ);
        let name = request + 2;
        sys::strcpy(name, r32(entry + E_PRIVATE));
        let mut end = name;
        let mut length = 6u32;
        if r8(name) != 0 {
            loop {
                let next = r8(end + 1);
                end += 1;
                length += 1;
                if next == 0 {
                    break;
                }
            }
        }
        sys::memmove(sys::static_addr(TEXT_OCTET), end + 1, 6);
        length += 7;
        w16(r32(entry + E_PRIVATE) + P_DEST_PORT, TFTP_SERVER_PORT);
        if sys::env_debug() != 0 {
            let to = sys::inet_ntoa(r32(r32(entry + E_PRIVATE) + P_DEST_ADDR));
            sys::printf(FMT_RRQ, &[r32(entry + E_PRIVATE), to]);
        }
        let mut tries = 0;
        loop {
            let private = r32(entry + E_PRIVATE);
            let socket = s16(private + P_SOCKET);
            if socket >= 0 {
                sys::free_socket(socket as u32);
                w16(r32(entry + E_PRIVATE) + P_SOCKET, 0xffff);
            }
            let mut id = *TRANSACTION.get();
            if id == 0 {
                id = get_rand(0x400, 0xffff);
                *TRANSACTION.get() = id;
            }
            *TRANSACTION.get() = id.wrapping_add(1);
            w16(rec + R_LOCAL_PORT, id.wrapping_add(1) & 0x3fff);
            tries += 1;
            if (device_control(fsop, IOCTL_BIND_PORT, r16(rec + R_LOCAL_PORT)) as i32) < 0 {
                sys::printf(MSG_BIND_FAILS, &[]);
                return u32::MAX;
            }
            if tries >= TFTP_TRIES {
                if sys::env_debug() != 0 {
                    sys::printf(MSG_NO_RESPONSE, &[]);
                }
                w32(r32(fsop + FS_ENTRY) + E_ERROR, ETIMEDOUT);
                return u32::MAX;
            }
            device_io(fsop, DEV_OP_WRITE, request, length);
            let got = tftp_wait(fsop);
            if got != 0 || r32(rec + R_DONE) != 0 {
                return got;
            }
        }
    })
}

/// Read the next block of the file into the record: the bytes in it, 0 when it was lost, -1
/// on an error. A block that is not the next one is acknowledged again and waited for.
pub fn tftpread(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    let block = r32(rec + R_BLOCK) as i32;
    if block < 0 {
        sys::printf(MSG_NO_CONNECTION, &[]);
        return u32::MAX;
    }
    if r32(rec + R_DONE) != 0 {
        return 0;
    }
    if (sys::env_debug() as i32) >= 2 {
        sys::printf(FMT_WAITING, &[(block + 1) as u32]);
    }
    let mut tries = 0;
    loop {
        let got = tftp_wait(fsop);
        if got != 0 {
            return got;
        }
        tries += 1;
        if r32(rec + R_DONE) != 0 {
            return got;
        }
        if tries >= TFTP_TRIES {
            if sys::env_debug() != 0 {
                sys::printf(MSG_GIVING_UP, &[]);
            }
            w32(r32(fsop + FS_ENTRY) + E_ERROR, ETIMEDOUT);
            return u32::MAX;
        }
        tftpack(fsop);
    }
}

/// Wait up to 30 seconds for a packet and handle it with `tftprecv`; 0 after a timeout.
pub fn tftp_wait(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let buffer = r32(fsop + FS_BUFFER);
    let rec = record(entry);
    let old_handler = sys::signal_set_handler(SIGNAL_TIMEOUT, sys::code_addr(wait_timeout));
    let old_timeout = sys::timeout_arm(0);
    let mut result = 0u32;
    if !sys::jump_guard(&WAIT_JUMP, || {
        sys::timeout_arm(TFTP_WAIT_SECONDS);
        loop {
            device_io_count(fsop, buffer, TFTP_READ_BYTES);
            let got = read_packet(fsop);
            result = tftprecv(fsop, buffer, got);
            if (sys::env_verbose() as i32) > 0 {
                sys::progress_spinner_tick();
            }
            if result != 0 || r32(rec + R_DONE) != 0 {
                break;
            }
        }
    }) {
        if sys::env_debug() != 0 {
            sys::printf(MSG_TFTP_TIMEOUT, &[]);
        }
        wait_done(old_handler, old_timeout);
        return 0;
    }
    wait_done(old_handler, old_timeout);
    result
}

/// A packet came in during a transfer. Data for the next block is kept in the record and
/// acknowledged; an error packet ends the transfer. Returns the bytes of data, 0 for a packet to
/// ignore, -1 for an error.
pub fn tftprecv(fsop: u32, packet: u32, len: i32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    if len < 4 {
        if sys::env_debug() != 0 {
            sys::printf(FMT_SHORT_PACKET, &[len as u32]);
        }
        return 0;
    }
    let block = r32(rec + R_BLOCK) as i32;
    let private = r32(entry + E_PRIVATE);
    if block > 0 {
        if r16(rec + R_SERVER_PORT) != r16(private + P_PEER_PORT) {
            if sys::env_debug() != 0 {
                sys::printf(FMT_WRONG_PORT, &[r16(private + P_PEER_PORT), r16(rec + R_SERVER_PORT)]);
            }
            return 0;
        }
        if r32(private + P_DEST_ADDR) != r32(private + P_PEER_ADDR) {
            if sys::env_debug() != 0 {
                sys::printf(FMT_WRONG_SERVER, &[sys::inet_ntoa(r32(private + P_PEER_ADDR))]);
            }
            return 0;
        }
    }
    let opcode = s16(packet);
    if opcode != TFTP_DATA as i32 {
        if opcode != TFTP_ERROR as i32 {
            if sys::env_debug() != 0 {
                sys::printf(FMT_BAD_OPCODE, &[opcode as u32]);
            }
            return 0;
        }
        if sys::env_verbose() != 0 {
            sys::printf(FMT_TFTP_ERROR, &[packet + 4, s16(packet + 2) as u32]);
        }
        let entry = r32(fsop + FS_ENTRY);
        if sys::strncmp(packet + 4, sys::static_addr(TEXT_BUSY), 0x17) == 0 {
            w32(entry + E_ERROR, EBUSY);
        } else {
            w32(entry + E_ERROR, EPROTO);
        }
        return u32::MAX;
    }
    let mut block = block;
    if block < 0 {
        let port = r16(private + P_PEER_PORT);
        w16(rec + R_SERVER_PORT, port);
        let private = r32(r32(fsop + FS_ENTRY) + E_PRIVATE);
        w16(private + P_DEST_PORT, port);
        let peer = r32(private + P_PEER_ADDR);
        if peer != r32(private + P_DEST_ADDR) {
            w32(private + P_DEST_ADDR, peer);
            if sys::env_debug() != 0 {
                sys::printf(FMT_SERVER_CHANGED, &[sys::inet_ntoa(r32(r32(r32(fsop + FS_ENTRY) + E_PRIVATE) + P_DEST_ADDR))]);
            }
        }
        w32(rec + R_BLOCK, 0);
        w32(rec + R_DONE, 0);
        block = 0;
    }
    let sent = r16(packet + 2);
    // Stock compares the next block number unmasked with the 16-bit one in the packet.
    let expected = (block as u32).wrapping_add(1);
    if expected != sent {
        if sys::env_debug() != 0 {
            sys::printf(FMT_WRONG_BLOCK, &[sent, expected]);
        }
        tftpack(fsop);
        return 0;
    }
    w32(rec + R_BLOCK, expected);
    let bytes = (len - 4) as u32;
    w32(rec + R_DATA, packet + 4);
    w32(rec + R_POSITION, 0);
    w32(rec + R_LEFT, bytes);
    if (sys::env_debug() as i32) >= 2 {
        sys::printf(FMT_GOT_BLOCK, &[r32(rec + R_BLOCK), bytes]);
    }
    if (bytes as i32) < TFTP_BLOCK_BYTES {
        w32(rec + R_DONE, 1);
    }
    tftpack(fsop);
    bytes
}

/// Acknowledge the last block received.
pub fn tftpack(fsop: u32) {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    let block = r32(rec + R_BLOCK) as i32;
    if block <= 0 {
        sys::printf(FMT_BOGUS_ACK, &[block as u32]);
        return;
    }
    sys::with_stack_words::<2, ()>(|packet| {
        w16(packet, TFTP_ACK);
        w16(packet + 2, r32(rec + R_BLOCK));
        if (sys::env_debug() as i32) >= 2 {
            sys::printf(FMT_SEND_ACK, &[r32(rec + R_BLOCK)]);
        }
        device_io(fsop, DEV_OP_WRITE, packet, TFTP_ACK_BYTES);
    });
}

/// Tell the server to stop: an error packet, "not defined".
pub fn tftpabort(fsop: u32) {
    sys::with_stack_words::<2, ()>(|packet| {
        w16(packet, TFTP_ERROR);
        w16(packet + 2, 3);
        if sys::env_debug() != 0 {
            sys::printf(MSG_ABORT, &[]);
        }
        device_io(fsop, DEV_OP_WRITE, packet, TFTP_ACK_BYTES);
    });
}

/// A pseudo-random number from `lo` up to but not including `hi`, from the clock's seconds.
pub fn get_rand(lo: i32, hi: i32) -> u32 {
    let t = sys::time_to_seconds();
    let (b0, b1, b2, b3) = (t & 0xff, (t & 0xff00) >> 8, (t & 0xff_0000) >> 16, t >> 24);
    let v = (b1.wrapping_mul(b2).wrapping_add(b0).wrapping_mul(b3) as i32) >> (t & 7);
    let range = hi.wrapping_sub(lo);
    let r = v.wrapping_abs().wrapping_rem(range).wrapping_add(lo);
    if sys::env_debug() != 0 {
        sys::printf(FMT_RAND, &[r as u32, range as u32]);
    }
    r as u32
}

/// How many bytes are ready to read now: the rest of the block in hand when the entry's
/// position is the record's, else 3 (nothing for that position).
pub fn read_status(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    if file_position(rec) == r32(entry + E_POSITION_LOW) && (r32(rec + R_LEFT) as i32) > 0 {
        w32(entry + E_COUNT, r32(rec + R_LEFT));
        return 0;
    }
    3
}

/// The file information record of the file: its name, the position, and the size of a member.
pub fn file_information(fsop: u32) -> u32 {
    let entry = r32(fsop + FS_ENTRY);
    let rec = record(entry);
    sys::with_stack_words::<0x11, ()>(|info| {
        sys::memset_zero(info, FI_BYTES);
        if r32(rec + R_MEMBER_BLOCK) != 0 {
            sys::strncpy(info + FI_NAME, rec + R_MEMBER, FI_NAME_BYTES);
            w32(info + FI_END_LOW, r32(rec + R_MEMBER_SIZE));
        } else {
            sys::strncpy(info + FI_NAME, r32(entry + E_PRIVATE), FI_NAME_BYTES);
        }
        w8(info + FI_ATTRIBUTES, FI_ATTR_FILE);
        w32(info + FI_POSITION_LOW, r32(r32(fsop + FS_ENTRY) + E_POSITION_LOW));
        w32(info + FI_TYPE, r32(r32(fsop + FS_COMPONENT) + COMPONENT_TYPE));
        if r32(r32(fsop + FS_ENTRY) + E_MODE) & MODE_DIRECTORY != 0 {
            w8(info + FI_ATTRIBUTES, FI_ATTR_DIRECTORY);
        }
        sys::memmove(info, r32(r32(fsop + FS_ENTRY) + E_BUFFER), FI_BYTES);
    });
    0
}

/// Whether the block is a tape directory: its magic number and a checksum of zero, or the
/// magic number of the other byte order, which is swapped in place and not checked further.
pub fn tpd_valid(block: u32) -> u32 {
    let magic = r32(block);
    if magic != TPD_MAGIC {
        if magic == TPD_MAGIC_SWAPPED {
            if sys::env_verbose() != 0 {
                sys::printf(MSG_SWAPPED_TPD, &[]);
            }
            tpd_swap(block);
            return 1;
        }
        return 0;
    }
    let mut sum = 0u32;
    let mut p = block;
    while p < block + TPD_BLOCK_BYTES {
        sum = sum.wrapping_add(r32(p));
        p += 4;
    }
    u32::from(sum == 0)
}

/// Find `member` ("name" or "(name)", an optional leading slash) in the directory at `dir` and
/// copy its entry to `out`. The name "/" matches without an entry: it gets a made-up one.
pub fn tpd_find(member: u32, dir: u32, out: u32) -> u32 {
    sys::with_stack_words::<0x20, u32>(|copy| {
        let mut name = member;
        if r8(name) == u32::from(b'(') {
            sys::strcpy(copy, name);
            name = copy + 1;
            let mut p = name;
            while r8(p) != 0 && r8(p) != u32::from(b')') {
                p += 1;
            }
            w8(p, 0);
        }
        if r8(name) == u32::from(b'/') && r8(name + 1) != 0 {
            let mut p = name;
            loop {
                let next = r8(p + 1);
                w8(p, next);
                p += 1;
                if next == 0 {
                    break;
                }
            }
        }
        if sys::strcmp(name, sys::static_addr(TEXT_SLASH)) == 0 {
            w8(out, u32::from(b'/'));
            w8(out + 1, 0);
            w32(out + TPD_ENTRY_BLOCK, u32::MAX);
            w32(out + TPD_ENTRY_SIZE, 0);
            return 1;
        }
        let mut entry = dir + TPD_FIRST_ENTRY;
        while entry < dir + TPD_BLOCK_BYTES {
            if sys::strncmp(name, entry, TPD_NAME_BYTES) == 0 {
                for i in 0..6 {
                    w32(out + 4 * i, r32(entry + 4 * i));
                }
                return 1;
            }
            entry += TPD_ENTRY_BYTES;
        }
        0
    })
}

/// List the entries of the directory that hold something.
pub fn tpd_list(dir: u32) {
    let mut entry = dir + TPD_FIRST_ENTRY;
    while entry < dir + TPD_BLOCK_BYTES {
        if r32(entry + TPD_ENTRY_SIZE) != 0 {
            sys::printf(FMT_TPD_ENTRY, &[entry, r32(entry + TPD_ENTRY_SIZE), r32(entry + TPD_ENTRY_BLOCK)]);
        }
        entry += TPD_ENTRY_BYTES;
    }
}

/// Swap the bytes of the words of a directory of the other byte order: the header words and the
/// block and size of each entry.
pub fn tpd_swap(dir: u32) {
    sys::swap_words(dir + 4, 7);
    for i in 0..20 {
        sys::swap_words(dir + 0x30 + i * TPD_ENTRY_BYTES, 2);
    }
}

// The names the module map gave routines other groups call, with its four-word call shape.
pub use tftp_dispatch as net_boot_fn_029cd8;

pub fn net_boot_fn_02bcc0(block: u32, _b: u32, _c: u32, _d: u32) -> u32 {
    tpd_valid(block)
}

pub fn net_boot_fn_02bd60(member: u32, dir: u32, out: u32, _d: u32) -> u32 {
    tpd_find(member, dir, out)
}
