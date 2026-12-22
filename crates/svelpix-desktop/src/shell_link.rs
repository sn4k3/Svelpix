//! MS-SHLLINK encoding for an executable target with no arguments.
//!
//! The target is stored in an `EnvironmentVariableDataBlock` (`HasExpString`)
//! rather than an ID list or `LinkInfo`: the shell resolves and launches such
//! a link, and building a shell ID list needs COM, which would need `unsafe`
//! outside the system codec modules. Without an ID list, the Properties dialog
//! and `IShellLink::GetPath` show no target; launching and Send to work.

use std::io;

const HEADER_SIZE: usize = 0x4c;
const LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];
// HasWorkingDir | HasIconLocation | IsUnicode | HasExpString
const LINK_FLAGS: u32 = 0x10 | 0x40 | 0x80 | 0x200;
const ENVIRONMENT_BLOCK_SIZE: usize = 0x314;
const ENVIRONMENT_BLOCK_SIGNATURE: u32 = 0xA000_0001;
/// `TargetAnsi` and `TargetUnicode` hold 260 characters including the NUL.
const MAX_TARGET_UNITS: usize = 259;

pub(crate) fn encode(target: &[u16], working_dir: &[u16]) -> io::Result<Vec<u8>> {
    let target_len = string_len(target)?;
    let working_dir_len = string_len(working_dir)?;
    if usize::from(target_len) > MAX_TARGET_UNITS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the program path is too long for a shortcut",
        ));
    }
    let mut bytes = vec![0; HEADER_SIZE];
    bytes[..4].copy_from_slice(&0x4cu32.to_le_bytes());
    bytes[4..20].copy_from_slice(&LINK_CLSID);
    bytes[20..24].copy_from_slice(&LINK_FLAGS.to_le_bytes());
    // IconIndex is zero (the first icon in the executable).
    bytes[60..64].copy_from_slice(&1u32.to_le_bytes()); // SW_SHOWNORMAL

    // StringData is counted in UTF-16 code units, with no terminators.
    bytes.extend(working_dir_len.to_le_bytes());
    write_utf16(&mut bytes, working_dir);
    bytes.extend(target_len.to_le_bytes());
    write_utf16(&mut bytes, target);

    // EnvironmentVariableDataBlock: size, signature, TargetAnsi[260],
    // TargetUnicode[520 bytes], both NUL-terminated.
    let block = bytes.len();
    bytes.resize(block + ENVIRONMENT_BLOCK_SIZE, 0);
    let size = u32::try_from(ENVIRONMENT_BLOCK_SIZE).map_err(io::Error::other)?;
    bytes[block..block + 4].copy_from_slice(&size.to_le_bytes());
    bytes[block + 4..block + 8].copy_from_slice(&ENVIRONMENT_BLOCK_SIGNATURE.to_le_bytes());
    for (i, &unit) in target.iter().enumerate() {
        bytes[block + 8 + i] = if unit <= 0x7f { unit as u8 } else { b'?' };
        bytes[block + 268 + 2 * i..block + 270 + 2 * i].copy_from_slice(&unit.to_le_bytes());
    }
    bytes.extend([0; 4]); // ExtraData TerminalBlock
    Ok(bytes)
}

fn string_len(units: &[u16]) -> io::Result<u16> {
    if units.is_empty() || units.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid shortcut path",
        ));
    }
    u16::try_from(units.len()).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

fn write_utf16(bytes: &mut Vec<u8>, units: &[u16]) {
    bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("32-bit field"))
    }

    fn utf16(bytes: &[u8]) -> String {
        let units: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|&unit| unit != 0)
            .collect();
        String::from_utf16(&units).expect("valid UTF-16 test path")
    }

    #[test]
    fn shell_link_layout_and_unicode_paths() {
        let working_dir = r"C:\Imágenes\写真 📷";
        let target = format!(r"{working_dir}\desktop.exe");
        let bytes = encode(
            &target.encode_utf16().collect::<Vec<_>>(),
            &working_dir.encode_utf16().collect::<Vec<_>>(),
        )
        .expect("encode test shortcut");
        assert_eq!(u32_at(&bytes, 0), 0x4c);
        assert_eq!(&bytes[4..20], &LINK_CLSID);
        assert_eq!(u32_at(&bytes, 20), 0x2d0);
        assert_eq!(u32_at(&bytes, 56), 0); // IconIndex
        assert_eq!(u32_at(&bytes, 60), 1); // ShowCommand

        let mut data = &bytes[HEADER_SIZE..];
        for expected in [working_dir, &target] {
            let length = usize::from(u16::from_le_bytes([data[0], data[1]])) * 2;
            assert_eq!(utf16(&data[2..2 + length]), expected);
            data = &data[2 + length..];
        }
        assert_eq!(u32_at(data, 0), 0x314);
        assert_eq!(u32_at(data, 4), 0xA000_0001);
        assert!(data[8..268].starts_with(b"C:\\Im?genes\\?? ??\\desktop.exe\0"));
        assert_eq!(utf16(&data[268..788]), target);
        assert_eq!(&data[0x314..], &[0; 4]);
    }

    #[test]
    fn rejects_paths_the_link_cannot_hold() {
        let dir: Vec<u16> = r"C:\Apps".encode_utf16().collect();
        assert!(encode(&[], &dir).is_err());
        assert!(encode(&[b'a'.into(), 0, b'b'.into()], &dir).is_err());
        let longest: Vec<u16> = std::iter::repeat_n(u16::from(b'a'), 259).collect();
        assert!(encode(&longest, &dir).is_ok());
        assert!(encode(&[longest.as_slice(), &[u16::from(b'a')]].concat(), &dir).is_err());
    }
}
