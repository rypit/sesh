//! Which build sesh's images and this command came from (specs/123):
//! each carries a stamp (data-model.md, Build stamp), and `sesh setup`,
//! `sesh up`, `sesh eval` and `sesh doctor` refuse a command and images
//! from different builds, naming `make setup`, before they change
//! anything.

use crate::host::compose::Compose;
use anyhow::Result;
use sesh_core::AgentsFile;

/// The label each of sesh's images carries its stamp under.
pub const LABEL: &str = "org.sesh.build";

/// What `make setup` is called, as the refusals name it.
pub const FIX: &str = "In the sesh checkout run `make setup`, which builds both from the checkout.";

/// This command's stamp, compiled in by `build.rs`.
pub fn this_command() -> &'static str {
    env!("SESH_BUILD")
}

/// Whether two stamps name the same build: equal, and neither `none`
/// (data-model.md).
pub fn same(a: &str, b: &str) -> bool {
    a == b && a != "none" && !a.is_empty()
}

/// A stamp as the refusals show it: a commit's first 12 characters, its
/// dirty mark kept, or what stands for none.
pub fn short(stamp: Option<&str>) -> String {
    match stamp {
        None | Some("") | Some("none") => "no recorded build".into(),
        Some(s) => match s.split_once("+dirty-") {
            Some((c, h)) => format!("{} with uncommitted changes ({h})", &c[..c.len().min(12)]),
            None => s[..s.len().min(12)].to_string(),
        },
    }
}

/// One of sesh's own images: the variable a test stack may name another
/// with, and its own name.
struct Own {
    var: &'static str,
    default: &'static str,
}

const GATEWAY: Own = Own {
    var: "SESH_GATEWAY_IMAGE",
    default: crate::gateway_image::DEFAULT,
};
const CONVERTER: Own = Own {
    var: "SESH_CONVERTER_IMAGE",
    default: "sesh-converter:dev",
};
const STUB: Own = Own {
    var: "SESH_STUB_IMAGE",
    default: "sesh-stub-llm:dev",
};
const EXECUTOR: Own = Own {
    var: "SESH_EXECUTOR_IMAGE",
    default: "sesh-executor:dev",
};
const RUNTIME: Own = Own {
    var: crate::runtime::IMAGE_VAR,
    default: crate::runtime::IMAGE,
};
const BROWSER: Own = Own {
    var: "SESH_BROWSER_IMAGE",
    default: "sesh-browser:dev",
};

/// What a stack of sesh's runs, for the check (research R5).
pub struct Stack<'a> {
    pub stub: bool,
    /// The agents it runs; `None` before setup has made any.
    pub agents: Option<&'a AgentsFile>,
}

/// The images of sesh's own a stack runs, each by the name the stack
/// uses: the gateway (which also runs the forwarders and the proxies),
/// and once agents exist the converter, an executor when one has
/// scripts, a runtime when one has one, the browser when one has it; the
/// stub in stub mode.
pub fn images_a_stack_runs(stack: &Stack, compose: &dyn Compose) -> Vec<String> {
    let mut own = vec![&GATEWAY];
    if stack.stub {
        own.push(&STUB);
    }
    if let Some(agents) = stack.agents {
        own.push(&CONVERTER);
        let any = |f: &dyn Fn(&sesh_core::Agent) -> bool| agents.agents.iter().any(f);
        if any(&|a| a.scripts) {
            own.push(&EXECUTOR);
        }
        if any(&|a| a.runtime.is_some()) {
            own.push(&RUNTIME);
        }
        if any(&|a| a.features.iter().any(|f| f == "browser")) {
            own.push(&BROWSER);
        }
    }
    let mut names: Vec<String> = own
        .into_iter()
        .map(|o| compose.image_named(o.var, o.default))
        .collect();
    names.dedup();
    names
}

/// The images of sesh's own the eval's stack runs (contracts/build-check.md):
/// the gateway, the stub (its fakes) and the browser always, an executor
/// for a run with scripts.
pub fn images_an_eval_runs(compose: &dyn Compose) -> Vec<String> {
    [&GATEWAY, &STUB, &BROWSER, &EXECUTOR]
        .into_iter()
        .map(|o| compose.image_named(o.var, o.default))
        .collect()
}

/// Refuses when one of `images` came from another build than this
/// command.
pub fn check_images(images: &[String], compose: &dyn Compose) -> Result<()> {
    if let Some(r) = refusal(
        &mismatches(images, compose, this_command())?,
        this_command(),
    ) {
        anyhow::bail!("{r}");
    }
    Ok(())
}

/// One line for each image that is on this machine and came from
/// another build than this command; an image that isn't there is left
/// to Compose.
pub fn mismatches(images: &[String], compose: &dyn Compose, command: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    for image in images {
        if compose.image_created(image)?.is_none() {
            continue;
        }
        let stamp = compose.image_label(image, LABEL)?;
        if !same(stamp.as_deref().unwrap_or("none"), command) {
            out.push(format!(
                "  {image} was built from {}",
                short(stamp.as_deref())
            ));
        }
    }
    Ok(out)
}

/// The refusal for `mismatches`, or `None` when there are none
/// (contracts/build-check.md).
pub fn refusal(mismatches: &[String], command: &str) -> Option<String> {
    (!mismatches.is_empty()).then(|| {
        format!(
            "sesh's images and this sesh command come from different builds:\n{}\n  this sesh command was built from {}\n{FIX}",
            mismatches.join("\n"),
            short(Some(command))
        )
    })
}

/// Refuses, before anything changes, when an image `stack` runs came
/// from another build than this command.
pub fn check(stack: &Stack, compose: &dyn Compose) -> Result<()> {
    check_images(&images_a_stack_runs(stack, compose), compose)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeCompose;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn a_stamp_matches_only_its_equal_and_none_matches_nothing() {
        // data-model.md, Build stamp.
        let dirty = format!("{C}+dirty-0a1b2c3d4e5f");
        assert!(same(C, C));
        assert!(same(&dirty, &dirty));
        assert!(!same(C, &dirty));
        assert!(!same(&dirty, &format!("{C}+dirty-ffffffffffff")));
        assert!(!same("none", "none"));
        assert!(!same("", ""));
        assert_eq!(short(Some(C)), "0123456789ab");
        assert_eq!(
            short(Some(&dirty)),
            "0123456789ab with uncommitted changes (0a1b2c3d4e5f)"
        );
        assert_eq!(short(Some("none")), "no recorded build");
        assert_eq!(short(None), "no recorded build");
    }

    #[test]
    fn this_command_carries_the_stamp_build_rs_gave_it() {
        let s = this_command();
        assert!(
            s == "none" || (s.len() >= 40 && s[..40].chars().all(|c| c.is_ascii_hexdigit())),
            "{s}"
        );
    }

    fn agent(id: &str, scripts: bool, runtime: bool, browser: bool) -> sesh_core::Agent {
        let mut features = vec!["web".to_string()];
        if browser {
            features.push("browser".into());
        }
        sesh_core::Agent {
            id: id.into(),
            name: "sesh".into(),
            owner: "ana".into(),
            token_sha256: "0".repeat(64),
            features,
            runtime: runtime.then(|| crate::runtime::NAME.to_string()),
            scripts,
            persona: None,
        }
    }

    #[test]
    fn the_images_checked_are_those_the_stack_runs() {
        // research R5.
        let c = FakeCompose::default();
        let none = Stack {
            stub: false,
            agents: None,
        };
        assert_eq!(images_a_stack_runs(&none, &c), ["sesh-gateway:dev"]);
        let empty = AgentsFile::default();
        let household = Stack {
            stub: false,
            agents: Some(&empty),
        };
        assert_eq!(
            images_a_stack_runs(&household, &c),
            ["sesh-gateway:dev", "sesh-converter:dev"]
        );
        let all = AgentsFile {
            agents: vec![agent("a", true, true, true)],
        };
        let stub = Stack {
            stub: true,
            agents: Some(&all),
        };
        assert_eq!(
            images_a_stack_runs(&stub, &c),
            [
                "sesh-gateway:dev",
                "sesh-stub-llm:dev",
                "sesh-converter:dev",
                "sesh-executor:dev",
                "sesh-runtime:dev",
                "sesh-browser:dev"
            ]
        );
        let plain = AgentsFile {
            agents: vec![agent("a", false, false, false)],
        };
        assert_eq!(
            images_a_stack_runs(
                &Stack {
                    stub: false,
                    agents: Some(&plain)
                },
                &c
            ),
            ["sesh-gateway:dev", "sesh-converter:dev"]
        );
        // A test stack's override is the image checked.
        c.named
            .borrow_mut()
            .push(("SESH_GATEWAY_IMAGE".into(), "sesh-gateway:ci".into()));
        assert_eq!(images_a_stack_runs(&none, &c), ["sesh-gateway:ci"]);
    }

    #[test]
    fn a_line_names_each_image_from_another_build_and_absent_ones_pass() {
        let c = FakeCompose::default();
        let images = vec![
            "sesh-gateway:dev".to_string(),
            "sesh-converter:dev".to_string(),
            "sesh-browser:dev".to_string(),
        ];
        c.labels
            .borrow_mut()
            .push(("sesh-gateway:dev".into(), Some(C.into())));
        c.labels
            .borrow_mut()
            .push(("sesh-converter:dev".into(), None));
        c.absent.borrow_mut().push("sesh-browser:dev".into());
        let lines = mismatches(&images, &c, "fedcba9876543210fedcba9876543210fedcba98").unwrap();
        assert_eq!(
            lines,
            [
                "  sesh-gateway:dev was built from 0123456789ab",
                "  sesh-converter:dev was built from no recorded build"
            ]
        );
        let r = refusal(&lines, "fedcba9876543210fedcba9876543210fedcba98").unwrap();
        assert!(r.starts_with("sesh's images and this sesh command come from different builds:\n"));
        assert!(
            r.contains("this sesh command was built from fedcba987654"),
            "{r}"
        );
        assert!(r.ends_with(FIX), "{r}");
        assert!(mismatches(&images[..1], &c, C).unwrap().is_empty());
        assert_eq!(refusal(&[], C), None);
    }

    #[test]
    fn the_fake_labels_every_image_with_this_build_unless_told() {
        let c = FakeCompose::default();
        let stack = Stack {
            stub: false,
            agents: None,
        };
        // A stamped command passes against the fake's default images; a
        // command built with no stamp matches nothing.
        if this_command() != "none" {
            check(&stack, &c).unwrap();
        }
        c.labels
            .borrow_mut()
            .push(("sesh-gateway:dev".into(), Some("another".into())));
        let e = check(&stack, &c).unwrap_err().to_string();
        assert!(e.contains("sesh-gateway:dev was built from another"), "{e}");
        assert!(e.contains("make setup"), "{e}");
    }
}
