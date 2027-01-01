//! The rule plugins `tangle check` runs, and the languages it analyses: shared by `check`,
//! `rules` and `format`, which judges exemptions against the same rule set.

use anyhow::Result;
use tangle_core::baseline;
use tangle_core::{Language, Project, Rule, RuleInfo, exempt};

pub fn languages() -> Vec<Box<dyn Language>> {
    vec![
        Box::new(tangle_lang_rust::RustLanguage),
        Box::new(tangle_lang_typescript::TypeScriptLanguage),
        Box::new(tangle_lang_python::PythonLanguage),
    ]
}

/// The `--only` families, besides rule ids.
pub const FAMILIES: [&str; 6] = ["graph", "unused", "shape", "a11y", "declarative", "external"];

/// Every rule plugin with the family `--only` selects it by. Declarative checks and the
/// external tools come from the project's config and files, so they exist only when one is given.
pub fn rules(
    strict: bool,
    project: Option<&Project>,
    jobs: usize,
    only: &[String],
) -> Result<Vec<(&'static str, Box<dyn Rule>)>> {
    let mut rules: Vec<(&'static str, Box<dyn Rule>)> = tangle_rules::default_rules()
        .into_iter()
        .map(|r| ("graph", r))
        .collect();
    if strict {
        rules.push(("graph", Box::new(tangle_rules::UnresolvedImports)));
    }
    rules.push(("unused", Box::new(tangle_rules::Unused)));
    rules.extend(tangle_shape::default_rules().into_iter().map(|r| ("shape", r)));
    rules.extend(tangle_a11y::default_rules().into_iter().map(|r| ("a11y", r)));
    if let Some(project) = project {
        let config = &project.config;
        let mut builtin: Vec<&str> = rules.iter().flat_map(|(_, r)| r.rules()).map(|i| i.id).collect();
        builtin.extend(META_RULES.iter().map(|i| i.id));
        if !strict {
            builtin.push(tangle_rules::unresolved::UNRESOLVED.id);
        }
        rules.push(("declarative", Box::new(tangle_declare::from_config(config, &builtin)?)));
        rules.push((
            "external",
            Box::new(tangle_external::from_config(
                config,
                project.root(),
                project.files(),
                jobs,
                only,
            )?),
        ));
    }
    Ok(rules)
}

/// Rule ids that are not plugins: exemption and baseline findings.
pub const META_RULES: [RuleInfo; 3] = [exempt::UNCITED, exempt::UNUSED, baseline::RULE];
