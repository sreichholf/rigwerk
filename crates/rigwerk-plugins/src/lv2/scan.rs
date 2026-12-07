//! Bundle discovery from Turtle.  Nothing here loads a binary.
//!
//! A bundle is a `.lv2` folder directly under a root.  A plugin is listed
//! only with an audio input, an audio output, and an `lv2:binary` this
//! platform can open.  An `lv2:isSideChain` port neither lists a plugin nor
//! counts as a channel.
//!
//! `lv2:EffectPlugin` never decides the list; only the class joins the
//! category line.  A plugin that needs something this host does not supply
//! is still listed, with `scan_error`.  That error is `PortTable::check`,
//! and the binary is the one `module::native_binary` would pick, so the
//! scan and the loader refuse the same plugins.

use std::path::{Path, PathBuf};

use super::module;
use super::ports::{has_property, port_nodes, PortTable};
use super::ttl::{self, TtlStore};

const LV2_PLUGIN: &str = "http://lv2plug.in/ns/lv2core#Plugin";
const LV2_INPUT_PORT: &str = "http://lv2plug.in/ns/lv2core#InputPort";
const LV2_OUTPUT_PORT: &str = "http://lv2plug.in/ns/lv2core#OutputPort";
const LV2_AUDIO_PORT: &str = "http://lv2plug.in/ns/lv2core#AudioPort";
const LV2_IS_SIDE_CHAIN: &str = "http://lv2plug.in/ns/lv2core#isSideChain";

const RDFS_SEE_ALSO: &str = "http://www.w3.org/2000/01/rdf-schema#seeAlso";
const DOAP_NAME: &str = "http://usefulinc.com/ns/doap#name";
const DOAP_MAINTAINER: &str = "http://usefulinc.com/ns/doap#maintainer";
const FOAF_NAME: &str = "http://xmlns.com/foaf/0.1/name";
const MAX_CANDIDATES: usize = 4096;
const MAX_CANDIDATE_STRING_BYTES: usize = 16 * 1024 * 1024;

struct CandidateBudget {
    rows: usize,
    bytes: usize,
}

impl Default for CandidateBudget {
    fn default() -> Self {
        Self {
            rows: MAX_CANDIDATES,
            bytes: MAX_CANDIDATE_STRING_BYTES,
        }
    }
}

impl CandidateBudget {
    fn claim(&mut self, bytes: usize) -> Result<(), String> {
        if self.rows == 0 {
            return Err("The LV2 scan metadata exceeds its candidate count limit.".to_owned());
        }
        let remaining = self
            .bytes
            .checked_sub(bytes)
            .ok_or_else(|| "The LV2 scan metadata exceeds its string byte limit.".to_owned())?;
        self.rows -= 1;
        self.bytes = remaining;
        Ok(())
    }
}

/// A bundle that only ships another platform's binary is left out.
#[cfg(target_os = "windows")]
pub(super) const PLATFORM_BINARY_EXTENSION: &str = "dll";
#[cfg(not(target_os = "windows"))]
pub(super) const PLATFORM_BINARY_EXTENSION: &str = "so";

/// One discovered LV2 effect.
#[derive(Clone, Debug)]
pub struct Lv2Candidate {
    /// The bundle folder the loader opens.
    pub path: PathBuf,
    pub plugin_uri: String,
    pub name: String,
    pub vendor: String,
    pub category: String,
    /// Main audio inputs, when that count is 1 or 2.  Side chains are out.
    pub channels: Option<u32>,
    /// Why the load is expected to fail.  The row stays listed.
    pub scan_error: Option<String>,
}

/// `LV2_PATH` replaces the defaults; `RIGWERK_LV2_PATH` is always appended.
pub fn scan_roots() -> Vec<PathBuf> {
    roots_from(
        std::env::var_os("LV2_PATH").as_deref(),
        std::env::var_os("RIGWERK_LV2_PATH").as_deref(),
        default_roots(),
    )
}

pub(super) fn roots_from(
    lv2_path: Option<&std::ffi::OsStr>,
    rigwerk_path: Option<&std::ffi::OsStr>,
    defaults: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut roots = match lv2_path {
        Some(list) => non_empty_paths(list),
        None => defaults,
    };
    if let Some(list) = rigwerk_path {
        roots.extend(non_empty_paths(list));
    }
    let mut unique: Vec<PathBuf> = Vec::with_capacity(roots.len());
    for root in roots {
        if !unique.contains(&root) {
            unique.push(root);
        }
    }
    unique
}

fn non_empty_paths(list: &std::ffi::OsStr) -> Vec<PathBuf> {
    std::env::split_paths(list)
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home).join(".lv2"));
        }
        roots.push(PathBuf::from("/usr/local/lib/lv2"));
        roots.push(PathBuf::from("/usr/lib/lv2"));
        roots.push(PathBuf::from("/usr/lib64/lv2"));
        if let Some(multiarch) = multiarch_root() {
            roots.push(multiarch);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            roots.push(PathBuf::from(appdata).join("LV2"));
        }
        if let Some(common) = std::env::var_os("CommonProgramFiles") {
            roots.push(PathBuf::from(common).join("LV2"));
        }
    }
    roots
}

/// Debian and Fedora install some bundles under the multiarch triplet.
#[cfg(target_os = "linux")]
fn multiarch_root() -> Option<PathBuf> {
    let triplet = match std::env::consts::ARCH {
        "x86_64" => "x86_64-linux-gnu",
        "aarch64" => "aarch64-linux-gnu",
        "x86" => "i386-linux-gnu",
        "arm" => "arm-linux-gnueabihf",
        "riscv64" => "riscv64-linux-gnu",
        "s390x" => "s390x-linux-gnu",
        "loongarch64" => "loongarch64-linux-gnu",
        _ => return None,
    };
    let root = PathBuf::from(format!("/usr/lib/{triplet}/lv2"));
    root.is_dir().then_some(root)
}

pub fn scan_library() -> Vec<Lv2Candidate> {
    let mut bundles = Vec::new();
    for root in scan_roots() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_bundle = path.is_dir()
                && path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("lv2"));
            if is_bundle {
                bundles.push(path);
            }
        }
    }
    bundles.sort();
    bundles.dedup();

    let mut found = Vec::new();
    for bundle in bundles {
        match scan_bundle(&bundle) {
            Ok(mut candidates) => found.append(&mut candidates),
            Err(error) => eprintln!("[audio-bridge] skipping {}: {error}", bundle.display()),
        }
    }
    found.sort_by_cached_key(|candidate| candidate.name.to_lowercase());
    found.dedup_by(|a, b| {
        a.path == b.path && a.plugin_uri == b.plugin_uri && a.name.eq_ignore_ascii_case(&b.name)
    });
    found
}

/// The loader and the scan share this, so a plugin's description is
/// assembled the same way in both.
pub(super) fn read_bundle(bundle: &Path) -> Result<(TtlStore, Vec<String>), String> {
    let root = bundle
        .canonicalize()
        .map_err(|error| format!("{}: {error}", bundle.display()))?;
    let contained = |path: &Path| -> Result<PathBuf, String> {
        let real = path
            .canonicalize()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if !real.starts_with(&root) {
            return Err(format!(
                "{}: LV2 metadata is outside its bundle.",
                path.display()
            ));
        }
        Ok(real)
    };
    let manifest = bundle.join("manifest.ttl");
    let mut loaded = vec![contained(&manifest)?];
    let mut store = TtlStore::new();
    store.load_file(&manifest)?;
    let plugins = store.subjects_of_type(LV2_PLUGIN);
    for plugin in &plugins {
        store.check_deadline()?;
        for link in store.iris(plugin, RDFS_SEE_ALSO) {
            store.check_deadline()?;
            let Ok(path) = ttl::path_from_file_uri(&link) else {
                continue;
            };
            let real = contained(&path)?;
            if loaded.contains(&real) {
                continue;
            }
            store.load_file(&path)?;
            loaded.push(real);
        }
    }
    store.check_deadline()?;
    Ok((store, plugins))
}

/// A file the manifest needs but cannot read fails the whole bundle.  A
/// `rdfs:seeAlso` that is not a file URI is ignored.
pub fn scan_bundle(bundle: &Path) -> Result<Vec<Lv2Candidate>, String> {
    let (store, plugins) = read_bundle(bundle)?;
    let mut found = Vec::new();
    let mut budget = CandidateBudget::default();
    for plugin in &plugins {
        store.check_deadline()?;
        if let Some(candidate) = candidate(bundle, &store, &plugins, plugin, &mut budget)? {
            found.push(candidate);
        }
    }
    store.check_deadline()?;
    found.sort_by_cached_key(|candidate| candidate.name.to_lowercase());
    Ok(found)
}

fn candidate(
    bundle: &Path,
    store: &TtlStore,
    plugins: &[String],
    plugin: &str,
    budget: &mut CandidateBudget,
) -> Result<Option<Lv2Candidate>, String> {
    store.check_deadline()?;
    // The loader's own choice of binary, without opening it.
    if module::native_binary(store, plugin, bundle).is_err() {
        return Ok(None);
    }
    let ports = read_ports(store, plugin);
    let main_inputs = match ports {
        Ok(ports) => {
            let main_inputs = ports
                .iter()
                .filter(|port| port.is_main() && port.input)
                .count();
            if main_inputs == 0 || !ports.iter().any(|port| port.is_main() && port.output) {
                return Ok(None);
            }
            main_inputs
        }
        Err(_) => 0,
    };
    store.check_deadline()?;
    let name = store
        .literal(plugin, DOAP_NAME)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            bundle
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("LV2 plugin")
                .to_owned()
        });
    let vendor = vendor(store, plugin);
    let category = category(store, plugin);
    let scan_error = PortTable::check(store, plugins, plugin);
    budget.claim(
        bundle.as_os_str().as_encoded_bytes().len()
            + plugin.len()
            + name.len()
            + vendor.len()
            + category.len()
            + scan_error.as_deref().map_or(0, str::len),
    )?;
    let candidate = Lv2Candidate {
        path: bundle.to_path_buf(),
        plugin_uri: plugin.to_owned(),
        name,
        vendor,
        category,
        channels: match main_inputs {
            1 | 2 => Some(main_inputs as u32),
            _ => None,
        },
        scan_error,
    };
    store.check_deadline()?;
    Ok(Some(candidate))
}

/// Whether the loader can connect a port is `PortTable::check`, not this.
struct Port {
    input: bool,
    output: bool,
    audio: bool,
    side_chain: bool,
}

impl Port {
    fn is_main(&self) -> bool {
        self.audio && !self.side_chain
    }
}

fn read_ports(store: &TtlStore, plugin: &str) -> Result<Vec<Port>, String> {
    port_nodes(store, plugin)?
        .into_iter()
        .map(|port| {
            store.check_deadline()?;
            let types = store.types(&port);
            let has = |kind: &str| types.iter().any(|declared| declared == kind);
            Ok(Port {
                input: has(LV2_INPUT_PORT),
                output: has(LV2_OUTPUT_PORT),
                audio: has(LV2_AUDIO_PORT),
                side_chain: has_property(store, &port, LV2_IS_SIDE_CHAIN),
            })
        })
        .collect()
}

fn vendor(store: &TtlStore, plugin: &str) -> String {
    let Some(maintainer) = store.iri(plugin, DOAP_MAINTAINER) else {
        return String::new();
    };
    store
        .literal(&maintainer, FOAF_NAME)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| local_name(maintainer.trim_end_matches('/')).to_owned())
}

fn category(store: &TtlStore, plugin: &str) -> String {
    let classes: Vec<String> = store
        .types(plugin)
        .iter()
        .filter(|kind| kind.as_str() != LV2_PLUGIN)
        .map(|kind| {
            let local = local_name(kind);
            local.strip_suffix("Plugin").unwrap_or(local).to_owned()
        })
        .filter(|name| !name.is_empty())
        .collect();
    if classes.is_empty() {
        "LV2 effect".to_owned()
    } else {
        classes.join(" · ")
    }
}

fn local_name(uri: &str) -> &str {
    uri.rsplit(['#', '/']).next().unwrap_or(uri)
}

#[cfg(test)]
mod tests;
