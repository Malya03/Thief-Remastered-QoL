// SPDX-License-Identifier: MPL-2.0
//! Paths in thief_mousefix.log, which users attach to bug reports: no user names in them. The user
//! profile folder becomes %USERPROFILE%, a Linux home under Wine's Z: drive becomes Z:\home\%USER%, and
//! any other folder named as the user becomes %USERNAME%.

/// `path` for the log. `profile` is %USERPROFILE%, `user` %USERNAME% (both may be unset).
#[must_use]
pub fn mask(path: &str, profile: Option<&str>, user: Option<&str>) -> String {
    let mut out = String::new();
    let mut rest = path;
    if let Some(p) = profile.filter(|p| !p.is_empty()) {
        let head = rest.get(..p.len());
        let next = rest.get(p.len()..).unwrap_or("");
        if head.is_some_and(|h| h.eq_ignore_ascii_case(p)) && (next.is_empty() || next.starts_with('\\')) {
            out.push_str("%USERPROFILE%");
            rest = next;
        }
    }
    let mut parts: Vec<String> = rest.split(['\\', '/']).map(str::to_owned).collect();
    let seps: Vec<char> = rest.chars().filter(|&c| c == '\\' || c == '/').collect();
    // Wine maps the Linux root as Z:, so a home folder shows as Z:\home\<Linux user>\...
    let home = parts.iter().position(|p| p.eq_ignore_ascii_case("home"));
    if let Some(h) = home.filter(|&h| h > 0 && parts.get(h - 1).is_some_and(|d| d.len() == 2 && d.ends_with(':')))
        && let Some(name) = parts.get_mut(h + 1).filter(|n| !n.is_empty())
    {
        "%USER%".clone_into(name);
    }
    if let Some(u) = user.filter(|u| u.len() > 1) {
        for p in &mut parts {
            if p.eq_ignore_ascii_case(u) {
                "%USERNAME%".clone_into(p);
            }
        }
    }
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            out.push(seps.get(i - 1).copied().unwrap_or('\\'));
        }
        out.push_str(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_user_names() {
        let p = Some("C:\\Users\\Alice");
        assert_eq!(mask("C:\\Users\\alice\\Game\\x.exe", p, Some("Alice")), "%USERPROFILE%\\Game\\x.exe");
        assert_eq!(mask("C:\\Users\\Alice2\\x", p, None), "C:\\Users\\Alice2\\x"); // only the whole folder
        assert_eq!(mask("D:\\Games\\alice\\Thief\\t.exe", p, Some("Alice")), "D:\\Games\\%USERNAME%\\Thief\\t.exe");
        assert_eq!(mask("Z:\\home\\bob\\SteamGames\\t.exe", Some("C:\\users\\steamuser"), Some("steamuser")),
                   "Z:\\home\\%USER%\\SteamGames\\t.exe");
        assert_eq!(mask("C:\\users\\steamuser\\AppData\\x.dll", Some("C:\\users\\steamuser"), Some("steamuser")),
                   "%USERPROFILE%\\AppData\\x.dll");
        assert_eq!(mask("C:\\windows\\system32\\a.dll", p, Some("Alice")), "C:\\windows\\system32\\a.dll");
        assert_eq!(mask("C:\\Users\\Alice", p, None), "%USERPROFILE%");
        assert_eq!(mask("x", None, Some("x")), "x"); // one-letter names are not masked
    }
}
