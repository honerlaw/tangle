//! Ruff's old codes, and what the pinned Ruff takes each one for. A rename may change the number
//! (`TCH006` is `TC010`, and `TC006` another rule), so each is listed.

const RENAMED: &[(&str, &str)] = &[
    ("I252", "TID252"),
    ("IC001", "ICN001"),
    ("IC002", "ICN001"),
    ("IC003", "ICN001"),
    ("IC004", "ICN001"),
    ("M001", "RUF100"),
    ("PDV002", "PD002"),
    ("PDV003", "PD003"),
    ("PDV004", "PD004"),
    ("PDV007", "PD007"),
    ("PDV008", "PD008"),
    ("PDV009", "PD009"),
    ("PDV010", "PD010"),
    ("PDV011", "PD011"),
    ("PDV012", "PD012"),
    ("PDV013", "PD013"),
    ("PDV015", "PD015"),
    ("PDV901", "PD901"),
    ("PGH001", "S307"),
    ("PGH002", "G010"),
    ("PIE802", "C419"),
    ("PLR1701", "SIM101"),
    ("PLW0117", "PLW0177"),
    ("PLW0130", "B033"),
    ("R501", "RET501"),
    ("R502", "RET502"),
    ("R503", "RET503"),
    ("R504", "RET504"),
    ("R505", "RET505"),
    ("R506", "RET506"),
    ("R507", "RET507"),
    ("R508", "RET508"),
    ("RUF004", "B026"),
    ("RUF011", "B035"),
    ("RUF025", "C420"),
    ("RUF035", "S704"),
    ("SIM111", "SIM110"),
    ("T001", "FIX001"),
    ("T002", "FIX002"),
    ("T003", "FIX003"),
    ("T004", "FIX004"),
    ("TCH001", "TC001"),
    ("TCH002", "TC002"),
    ("TCH003", "TC003"),
    ("TCH004", "TC004"),
    ("TCH005", "TC005"),
    ("TCH006", "TC010"),
    ("TCH010", "TC010"),
    ("TRIO100", "ASYNC100"),
    ("TRIO105", "ASYNC105"),
    ("TRIO109", "ASYNC109"),
    ("TRIO110", "ASYNC110"),
    ("TRIO115", "ASYNC115"),
    ("TRY200", "B904"),
    ("TRY302", "TRY203"),
    ("TYP001", "TC001"),
    ("U001", "UP001"),
    ("U003", "UP003"),
    ("U004", "UP004"),
    ("U005", "UP005"),
    ("U006", "UP006"),
    ("U007", "UP007"),
    ("U008", "UP008"),
    ("U009", "UP009"),
    ("U010", "UP010"),
    ("U011", "UP011"),
    ("U012", "UP012"),
    ("U013", "UP013"),
    ("U014", "UP014"),
    ("U015", "UP015"),
    ("U017", "UP017"),
    ("U019", "UP019"),
];

/// The code Ruff knows a rule by now.
pub fn today(code: &str) -> &str {
    RENAMED
        .iter()
        .find(|(old, _)| *old == code)
        .map_or(code, |(_, new)| new)
}

/// What Ruff calls the rules by now whose old code `selected` takes.
pub fn successors(selected: impl Fn(&str) -> bool) -> Vec<&'static str> {
    RENAMED
        .iter()
        .filter(|(old, _)| selected(old))
        .map(|(_, new)| *new)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::RENAMED;
    use std::process::Command;

    /// A wrong entry would exempt a rule nobody turned off, so the pinned Ruff is asked for each.
    #[test]
    fn the_pinned_ruff_renames_each_code_so() {
        if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
            eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff and ask it");
            return;
        }
        let old: Vec<&str> = RENAMED.iter().map(|(old, _)| *old).collect();
        let mut ruff = Command::new(crate::catalog::ready("ruff").unwrap().program);
        ruff.args(["check", "--isolated", "--no-cache", "--stdin-filename=a.py", "--select"]);
        let out = ruff
            .arg(old.join(","))
            .arg("-")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        for (old, new) in RENAMED {
            assert!(
                said.contains(&format!("`{old}` has been remapped to `{new}`")),
                "{old} {new}: {said}"
            );
        }
    }
}
