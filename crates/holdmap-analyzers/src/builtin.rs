//! Dispatch first-party built-in analyzers by manifest id.

use crate::input::AnalyzerInput;
use crate::manifest::AnalyzerManifest;
use crate::osv::OsvRunner;
use crate::runner::{AnalyzerRunner, RawOutput, RunContext, RunError};
use crate::unicode::UnicodeRunner;

/// Routes `holdmap.osv` and `holdmap.unicode`.
pub struct BuiltinRouter {
    osv: OsvRunner,
    unicode: UnicodeRunner,
}

impl BuiltinRouter {
    /// Production wiring.
    pub fn production() -> Self {
        Self {
            osv: OsvRunner::with_default_transport(),
            unicode: UnicodeRunner,
        }
    }

    /// Test wiring around an OSV runner.
    pub fn with_osv(osv: OsvRunner) -> Self {
        Self {
            osv,
            unicode: UnicodeRunner,
        }
    }
}

impl AnalyzerRunner for BuiltinRouter {
    fn run(
        &self,
        manifest: &AnalyzerManifest,
        input: &AnalyzerInput,
        cx: &RunContext,
    ) -> Result<Vec<RawOutput>, RunError> {
        match manifest.id.as_str() {
            "holdmap.unicode" => self.unicode.run(manifest, input, cx),
            _ => self.osv.run(manifest, input, cx),
        }
    }
}
