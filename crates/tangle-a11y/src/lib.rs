//! React Native accessibility rules: a pressable with neither a role nor a label, a role React
//! Native does not accept, an image with neither a description nor a decorative mark, and a text
//! input with no label.
//!
//! An element is judged when its name is bound to one of `react-native`'s own exports, or when
//! the repository names it in `components` (given on any of the four rules, it applies to all).
//! Nothing that tangle cannot read as a literal is reported: a spread may carry a missing prop,
//! and a value that is not a literal counts as present.

mod ancestors;
mod bindings;
mod element;
mod judge;
mod kinds;
mod options;
mod roles;

use judge::{Check, judge};
use kinds::Kinds;
use options::Selection;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use tangle_core::{Finding, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint};
use tangle_shape::Lang;

const OPTIONS: &[&str] = &["paths", "exclude", "components"];

pub const PRESSABLE_ROLE_OR_LABEL: RuleInfo = RuleInfo {
    id: "a11y-pressable-role-or-label",
    summary: "A React Native pressable with neither a role nor a label",
    default_severity: Severity::Error,
    options: OPTIONS,
};

pub const VALID_ROLE: RuleInfo = RuleInfo {
    id: "a11y-valid-role",
    summary: "An `accessibilityRole` or `role` React Native does not accept",
    default_severity: Severity::Error,
    options: OPTIONS,
};

pub const IMAGE_DESCRIPTION: RuleInfo = RuleInfo {
    id: "a11y-image-description",
    summary: "A React Native image with neither a description nor a decorative mark",
    default_severity: Severity::Error,
    options: OPTIONS,
};

pub const TEXT_INPUT_LABEL: RuleInfo = RuleInfo {
    id: "a11y-text-input-label",
    summary: "A React Native text input with no label",
    default_severity: Severity::Error,
    options: OPTIONS,
};

/// The four rules, in the order of [`Check`].
const RULES: [(Check, RuleInfo); 4] = [
    (Check::PressableRoleOrLabel, PRESSABLE_ROLE_OR_LABEL),
    (Check::ValidRole, VALID_ROLE),
    (Check::ImageDescription, IMAGE_DESCRIPTION),
    (Check::TextInputLabel, TEXT_INPUT_LABEL),
];

/// The accessibility rules.
#[must_use]
pub fn default_rules() -> Vec<Box<dyn Rule>> {
    vec![Box::new(ReactNativeA11y)]
}

pub struct ReactNativeA11y;

impl Rule for ReactNativeA11y {
    fn rules(&self) -> Vec<RuleInfo> {
        RULES.iter().map(|(_, i)| *i).collect()
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let selection = Selection::read(ws, ctx, &RULES)?;
        if selection.is_empty() {
            return Ok(Vec::new());
        }
        let project = ws.project();
        let found: Vec<Vec<Finding>> = selection
            .files()
            .par_iter()
            .map(|rel| -> anyhow::Result<Vec<Finding>> {
                let text = project.read(rel)?;
                Ok(file_findings(rel, &text, &selection))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(found.into_iter().flatten().collect())
    }
}

/// One file's findings, for the rules that select it. A file that mentions neither
/// `react-native` nor a named component is not parsed.
fn file_findings(rel: &Path, text: &str, selection: &Selection) -> Vec<Finding> {
    if !text.contains(bindings::MODULE) && !selection.components.keys().any(|c| text.contains(c.as_str())) {
        return Vec::new();
    }
    let Some(tree) = Lang::Tsx.parse(text) else {
        return Vec::new();
    };
    let root = tree.root_node();
    let src = text.as_bytes();
    let kinds = Kinds {
        bindings: bindings::Bindings::read(root, src),
        components: &selection.components,
    };
    let file = rel.to_string_lossy().replace('\\', "/");
    judge(root, src, &kinds)
        .into_iter()
        .filter_map(|v| {
            let (_, info) = RULES.iter().find(|(c, _)| *c == v.check)?;
            let severity = selection.severity(info.id, rel)?;
            Some(Finding {
                rule_id: info.id.to_string(),
                severity,
                message: v.message,
                location: Site {
                    file: PathBuf::from(rel),
                    span: Span::from_node_in(&v.tag, src),
                },
                related: Vec::new(),
                fingerprint: fingerprint(info.id, &[format!("{file}\n{}", v.name)]),
                metric: None,
                members: Vec::new(),
                quantity: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
