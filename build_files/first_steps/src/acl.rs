// Rights to one more account on a file of root's: an access control list, as
// the kernel keeps it and as `setfacl` writes it.

/// The extended attribute where the kernel keeps a file's list
pub const NAME: &str = "system.posix_acl_access";

/// The list of a file of `mode` that the account `uid` has `rights` on too
/// (4: reads it, 5: also goes through it, a folder): the owner, the
/// account, the group, the mask (the most the account and the group get)
/// and the others, each a tag, rights and an id, after the version
pub fn with_account(mode: u32, uid: u32, rights: u32) -> Vec<u8> {
    const NONE: u32 = u32::MAX;
    let group = (mode >> 3) & 7;
    let entries = [
        (0x01, (mode >> 6) & 7, NONE),
        (0x02, rights, uid),
        (0x04, group, NONE),
        (0x10, group | rights, NONE),
        (0x20, mode & 7, NONE),
    ];
    let mut acl = 2u32.to_le_bytes().to_vec();
    for (tag, rights, id) in entries {
        acl.extend_from_slice(&u16::to_le_bytes(tag));
        acl.extend_from_slice(&(rights as u16).to_le_bytes());
        acl.extend_from_slice(&id.to_le_bytes());
    }
    acl
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `setfacl -m u:1001:r` on files of these modes and `u:1001:rx` on a
    /// folder, read back with `getfattr -e hex`
    #[test]
    fn acls_as_setfacl_writes_them() {
        let hex =
            |acl: Vec<u8>| -> String { acl.iter().map(|byte| format!("{byte:02x}")).collect() };
        for (mode, rights, acl) in [
            (
                0o640,
                4,
                "01000600ffffffff02000400e903000004000400ffffffff10000400ffffffff20000000ffffffff",
            ),
            (
                0o600,
                4,
                "01000600ffffffff02000400e903000004000000ffffffff10000400ffffffff20000000ffffffff",
            ),
            (
                0o644,
                4,
                "01000600ffffffff02000400e903000004000400ffffffff10000400ffffffff20000400ffffffff",
            ),
            (
                0o700,
                5,
                "01000700ffffffff02000500e903000004000000ffffffff10000500ffffffff20000000ffffffff",
            ),
        ] {
            assert_eq!(
                hex(with_account(mode, 1001, rights)),
                format!("02000000{acl}"),
                "{mode:o}"
            );
        }
    }
}
