// What an os-release file says of a system: of the one that runs (edition.rs),
// of each one on the disk (boot_names.rs).

/// A value of an os-release file ("IMAGE_VERSION"), None when missing or
/// empty
pub fn value(os_release: &str, key: &str) -> Option<String> {
    os_release
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim_matches('"').to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_value_of_os_release() {
        let text = "NAME=\"Sterenn OS\"\nIMAGE_VERSION=\"45.20261130.1\"\nVERSION_ID=45\nEMPTY=\n";
        let value = |key| super::value(text, key);
        assert_eq!(value("IMAGE_VERSION").as_deref(), Some("45.20261130.1"));
        assert_eq!(value("VERSION_ID").as_deref(), Some("45"));
        assert_eq!(value("VERSION"), None);
        assert_eq!(value("EMPTY"), None);
    }
}
