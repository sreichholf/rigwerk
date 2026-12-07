//! The port table, the control ranges and the port buffers.
//!
//! Read once from the bundle's Turtle and never changed: both halves share
//! the ranges, and the audio thread takes no lock.  Every Turtle rule a load
//! is refused by lives here, and the scan reports the same refusal
//! (`PortTable::check`).  Refusal never depends on the sample rate: an
//! `lv2:sampleRate` bound is scaled and kept in a float's range.
//!
//! Indices must be unique but need not be contiguous.  The buffer slot is
//! the port's position; `PortSlot::port` keeps the declared index for
//! `connect_port`.  Audio ports are mono.  The main pair is the first up to
//! two inputs and outputs that are not `lv2:isSideChain`; anything else
//! gets a buffer and is otherwise ignored, so an auxiliary input only hears
//! silence.  A `pprops:notOnGUI` control is not a parameter, but its buffer
//! still starts at `lv2:default`: a hidden enable that defaults to 1 must
//! not run at 0.
//!
//! An atom port is connected to an `atom:Sequence`, the only buffer type
//! supplied: another `atom:bufferType` is a load error, or NULL when the
//! port is `lv2:connectionOptional`.  Before every `run` an input is an
//! empty sequence and an output an `atom:Chunk` sized to the space the
//! plugin may write, as the atom spec requires.  Pointers handed to
//! `connect_port` never move, so connecting once is enough, and nothing
//! here allocates after construction.

use std::collections::HashSet;
use std::ffi::c_void;
#[cfg(any(test, feature = "test-support"))]
use std::path::Path;
use std::sync::Arc;

use lv2_sys::{LV2_Atom_Sequence, LV2_Atom_Sequence_Body, LV2_Descriptor, LV2_Handle};

use crate::plugins::{ParamIds, PluginParamView, MAX_AUDIO_PORTS};

use super::host::{SUPPLIED_OPTIONS, SUPPORTED};
#[cfg(any(test, feature = "test-support"))]
use super::scan::read_bundle;
use super::state;
use super::ttl::TtlStore;
use super::urid;

const LV2_INPUT_PORT: &str = "http://lv2plug.in/ns/lv2core#InputPort";
const LV2_OUTPUT_PORT: &str = "http://lv2plug.in/ns/lv2core#OutputPort";
const LV2_AUDIO_PORT: &str = "http://lv2plug.in/ns/lv2core#AudioPort";
const LV2_CONTROL_PORT: &str = "http://lv2plug.in/ns/lv2core#ControlPort";
const LV2_CV_PORT: &str = "http://lv2plug.in/ns/lv2core#CVPort";
const ATOM_ATOM_PORT: &str = "http://lv2plug.in/ns/ext/atom#AtomPort";

const LV2_PORT: &str = "http://lv2plug.in/ns/lv2core#port";
const LV2_INDEX: &str = "http://lv2plug.in/ns/lv2core#index";
const LV2_SYMBOL: &str = "http://lv2plug.in/ns/lv2core#symbol";
const LV2_NAME: &str = "http://lv2plug.in/ns/lv2core#name";
const LV2_DEFAULT: &str = "http://lv2plug.in/ns/lv2core#default";
const LV2_MINIMUM: &str = "http://lv2plug.in/ns/lv2core#minimum";
const LV2_MAXIMUM: &str = "http://lv2plug.in/ns/lv2core#maximum";
const LV2_SAMPLE_RATE: &str = "http://lv2plug.in/ns/lv2core#sampleRate";
const LV2_INTEGER: &str = "http://lv2plug.in/ns/lv2core#integer";
const LV2_ENUMERATION: &str = "http://lv2plug.in/ns/lv2core#enumeration";
const LV2_TOGGLED: &str = "http://lv2plug.in/ns/lv2core#toggled";
const LV2_SCALE_POINT: &str = "http://lv2plug.in/ns/lv2core#scalePoint";
const LV2_DESIGNATION: &str = "http://lv2plug.in/ns/lv2core#designation";
const LV2_CONNECTION_OPTIONAL: &str = "http://lv2plug.in/ns/lv2core#connectionOptional";
const LV2_IS_SIDE_CHAIN: &str = "http://lv2plug.in/ns/lv2core#isSideChain";
const LV2_LATENCY: &str = "http://lv2plug.in/ns/lv2core#latency";
const LV2_REPORTS_LATENCY: &str = "http://lv2plug.in/ns/lv2core#reportsLatency";
const LV2_REQUIRED_FEATURE: &str = "http://lv2plug.in/ns/lv2core#requiredFeature";
const LV2_PORT_PROPERTY: &str = "http://lv2plug.in/ns/lv2core#portProperty";
const OPTS_REQUIRED_OPTION: &str = "http://lv2plug.in/ns/ext/options#requiredOption";
const ATOM_BUFFER_TYPE: &str = "http://lv2plug.in/ns/ext/atom#bufferType";
const ATOM_SEQUENCE_IRI: &str = "http://lv2plug.in/ns/ext/atom#Sequence";

const BUF_SIZE_FIXED: &str = "http://lv2plug.in/ns/ext/buf-size#fixedBlockLength";
const BUF_SIZE_POWER_OF_TWO: &str = "http://lv2plug.in/ns/ext/buf-size#powerOf2BlockLength";
const LOG_LOG: &str = "http://lv2plug.in/ns/ext/log#log";
const STATE_MAKE_PATH: &str = "http://lv2plug.in/ns/ext/state#makePath";
const INSTANCE_ACCESS: &str = "http://lv2plug.in/ns/ext/instance-access";
const DATA_ACCESS: &str = "http://lv2plug.in/ns/ext/data-access";
const RESIZE_PORT: &str = "http://lv2plug.in/ns/ext/resize-port#resize-port";
const UI_PREFIX: &str = "http://lv2plug.in/ns/extensions/ui#";

const RDF_VALUE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#value";
const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";

const PPROPS_LOGARITHMIC: &str = "http://lv2plug.in/ns/ext/port-props#logarithmic";
const PPROPS_NOT_ON_GUI: &str = "http://lv2plug.in/ns/ext/port-props#notOnGUI";

const RSZ_MINIMUM_SIZE: &str = "http://lv2plug.in/ns/ext/resize-port#minimumSize";

const UNITS_UNIT: &str = "http://lv2plug.in/ns/extensions/units#unit";
const UNITS_SYMBOL: &str = "http://lv2plug.in/ns/extensions/units#symbol";

/// An input is cleared to an empty sequence of this type.
const ATOM_SEQUENCE: &std::ffi::CStr = c"http://lv2plug.in/ns/ext/atom#Sequence";

/// An output's type before `run`: space the plugin may fill.
const ATOM_CHUNK: &std::ffi::CStr = c"http://lv2plug.in/ns/ext/atom#Chunk";

/// Event bytes, sequence header excluded.  `rsz:minimumSize` can only
/// raise it.
pub(super) const ATOM_CAPACITY: u32 = 8192;

/// A broken description must not size a buffer without bound.
const MAX_ATOM_BYTES: u64 = 16 * 1024 * 1024;

/// A broken description must not size buffers without bound.
const MAX_PORTS: usize = 512;
const MAX_SCALE_POINTS: usize = 4096;
const MAX_PARAMETER_STRING_BYTES: usize = 4 * 1024 * 1024;

struct ParameterBudget {
    points: usize,
    bytes: usize,
}

impl Default for ParameterBudget {
    fn default() -> Self {
        Self {
            points: MAX_SCALE_POINTS,
            bytes: MAX_PARAMETER_STRING_BYTES,
        }
    }
}

impl ParameterBudget {
    fn string(&mut self, value: &str) -> Result<String, String> {
        self.bytes = self.bytes.checked_sub(value.len()).ok_or_else(|| {
            "The LV2 parameter metadata exceeds its string byte limit.".to_owned()
        })?;
        Ok(value.to_owned())
    }
}

const NO_DEFAULT_STATE: &str =
    "The LV2 plugin requires state:loadDefaultState, but its bundle has no state:state to restore.";

/// One mono port per channel of the main pair.
const MAIN_CHANNELS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PortKind {
    Audio,
    Control,
    Atom,
    Cv,
    /// An optional port of a kind this host has no buffer for.  It is
    /// connected to NULL, which `lv2:connectionOptional` allows.
    Other,
}

#[derive(Clone, Debug)]
pub struct PortInfo {
    pub(super) index: u32,
    pub(super) kind: PortKind,
    pub(super) input: bool,
    /// `lv2:isSideChain`: never part of the main pair.
    pub(super) side_chain: bool,
    /// Event bytes, header excluded: [`ATOM_CAPACITY`] or
    /// `rsz:minimumSize`, whichever is larger.  0 for any other port.
    pub(super) capacity: u32,
    /// A control input's `lv2:default`, scaled like its range, until a value
    /// is set.  0 for any other port.
    pub(super) default: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ScalePoint {
    pub(super) value: f64,
    pub(super) label: String,
}

/// Immutable after load, so both halves read it without a lock.  Bounds
/// already carry any `lv2:sampleRate` scaling.
#[derive(Clone, Debug)]
pub struct Lv2Range {
    /// 32-bit FNV-1a of the port symbol.
    pub(super) id: u32,
    /// The control buffer in [`PortBuffers`].
    pub(super) slot: usize,
    pub(super) name: String,
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) default: f64,
    /// Integer, enumeration and toggled controls snap to whole values.
    pub(super) stepped: bool,
    pub(super) logarithmic: bool,
    pub(super) read_only: bool,
    /// 0 when the control is continuous.
    pub(super) step_count: i32,
    pub(super) unit: String,
    pub(super) points: Vec<ScalePoint>,
}

impl Lv2Range {
    pub(super) fn normalise(&self, native: f64) -> f64 {
        if !native.is_finite() {
            return 0.0;
        }
        let span = self.max - self.min;
        if !span.is_finite() || span <= 0.0 {
            return 0.0;
        }
        let value = if self.logarithmic && self.min > 0.0 && native > 0.0 {
            (native / self.min).ln() / (self.max / self.min).ln()
        } else {
            (native - self.min) / span
        };
        value.clamp(0.0, 1.0)
    }

    pub(super) fn denormalise(&self, value: f64) -> f64 {
        let value = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // The loader orders the bounds, but a hand-built range must not make
        // `clamp` panic (`min > max`) or see a NaN.
        if !self.min.is_finite() || !self.max.is_finite() || self.max <= self.min {
            return if self.min.is_finite() { self.min } else { 0.0 };
        }
        let native = if self.logarithmic && self.min > 0.0 {
            self.min * (self.max / self.min).powf(value)
        } else {
            self.min + value * (self.max - self.min)
        };
        if self.stepped {
            native.round().clamp(self.min, self.max)
        } else {
            native.clamp(self.min, self.max)
        }
    }

    /// A continuous control shows its value even when it has scale points.
    pub(super) fn display(&self, native: f64) -> String {
        let native = if native.is_finite() {
            native
        } else {
            self.default
        };
        if self.stepped {
            if let Some(point) = self.nearest_point(native) {
                return point.label.clone();
            }
        }
        let decimals = if self.stepped && self.unit.is_empty() {
            0
        } else {
            2
        };
        if self.unit.is_empty() {
            format!("{native:.decimals$}")
        } else {
            format!("{native:.decimals$} {}", self.unit)
        }
    }

    fn nearest_point(&self, native: f64) -> Option<&ScalePoint> {
        self.points.iter().min_by(|a, b| {
            (a.value - native)
                .abs()
                .total_cmp(&(b.value - native).abs())
        })
    }

    pub(super) fn view(&self, native: f64) -> PluginParamView {
        PluginParamView {
            id: self.id,
            name: self.name.clone(),
            value: self.normalise(native),
            default: self.normalise(self.default),
            step_count: self.step_count,
            unit: self.unit.clone(),
            display: self.display(native),
            read_only: self.read_only,
        }
    }
}

pub struct PortTable {
    /// Index order.  The position is the buffer slot, not `lv2:index`.
    pub(super) ports: Vec<PortInfo>,
    /// Writable inputs, then read-only outputs.
    pub(super) ranges: Vec<Lv2Range>,
    pub(super) ids: Arc<ParamIds>,
    /// The latency report's buffer slot.
    pub(super) latency: Option<usize>,
}

impl PortTable {
    /// The loader parses once and calls [`Self::read_store`].  This is the
    /// form a caller with only a bundle uses.
    #[cfg(any(test, feature = "test-support"))]
    pub fn read(bundle: &Path, plugin_uri: &str, sample_rate: u32) -> Result<Self, String> {
        let (store, plugins) = read_bundle(bundle)?;
        Self::read_store(&store, &plugins, plugin_uri, sample_rate)
    }

    /// Every Turtle rule a load is refused by.  The scan lists the same
    /// error ([`Self::check`]).  Plugin-level reasons, joined by "; ", then
    /// the first port rule.
    pub(super) fn read_store(
        store: &TtlStore,
        plugins: &[String],
        plugin_uri: &str,
        sample_rate: u32,
    ) -> Result<Self, String> {
        store.check_deadline()?;
        if !plugins.iter().any(|plugin| plugin == plugin_uri) {
            return Err(format!("The LV2 bundle does not declare {plugin_uri}."));
        }
        let mut reasons: Vec<String> = store
            .iris(plugin_uri, LV2_REQUIRED_FEATURE)
            .iter()
            .filter(|feature| !SUPPORTED.contains(&feature.as_str()))
            .map(|feature| blocked_reason(feature))
            .collect();
        reasons.extend(missing_options(store, plugin_uri));
        // The feature can only be offered with something to restore.
        if state::requires_load_default(store, plugin_uri)
            && state::default_state(store, plugin_uri).is_none()
        {
            reasons.push(NO_DEFAULT_STATE.to_owned());
        }
        store.check_deadline()?;
        match Self::read_table(store, plugin_uri, sample_rate) {
            Ok(table) if reasons.is_empty() => Ok(table),
            Ok(_) => Err(reasons.join("; ")),
            Err(error) => {
                reasons.push(error);
                Err(reasons.join("; "))
            }
        }
    }

    /// Without loading anything.  The answer never depends on the sample
    /// rate, so the rate checked with is arbitrary.
    pub(super) fn check(store: &TtlStore, plugins: &[String], plugin_uri: &str) -> Option<String> {
        Self::read_store(store, plugins, plugin_uri, 48_000).err()
    }

    fn read_table(store: &TtlStore, plugin_uri: &str, sample_rate: u32) -> Result<Self, String> {
        let (mut ports, nodes) = read_ports(store, plugin_uri)?;
        // Per direction.  The chain cannot wire more than this many inputs
        // or outputs.
        let audio_inputs = ports
            .iter()
            .filter(|port| port.kind == PortKind::Audio && port.input)
            .count();
        let audio_outputs = ports
            .iter()
            .filter(|port| port.kind == PortKind::Audio && !port.input)
            .count();
        if audio_inputs > MAX_AUDIO_PORTS || audio_outputs > MAX_AUDIO_PORTS {
            return Err(format!(
                "This LV2 plugin declares more than {MAX_AUDIO_PORTS} audio inputs or outputs."
            ));
        }

        let mut latency = None;
        for (slot, (port, node)) in ports.iter().zip(&nodes).enumerate() {
            store.check_deadline()?;
            if port.kind != PortKind::Control || port.input {
                continue;
            }
            if is_latency_port(store, node) {
                latency = Some(slot);
            }
        }

        // A latency or `notOnGUI` control is not a parameter, but a hidden
        // input still gets its default.
        let mut ranges = Vec::new();
        let mut symbols = Vec::new();
        let mut indexes = Vec::new();
        let mut defaults = Vec::new();
        let mut budget = ParameterBudget::default();
        for input in [true, false] {
            for (slot, (port, node)) in ports.iter().zip(&nodes).enumerate() {
                store.check_deadline()?;
                if port.kind != PortKind::Control || port.input != input {
                    continue;
                }
                if Some(slot) == latency {
                    continue;
                }
                let range = read_range(store, node, slot, !input, sample_rate, &mut budget)?;
                if input {
                    defaults.push((slot, range.default as f32));
                }
                if has_property(store, node, PPROPS_NOT_ON_GUI) {
                    continue;
                }
                ranges.push(range);
                symbols.push(store.literal(node, LV2_SYMBOL).unwrap_or_default());
                indexes.push(port.index);
            }
        }
        for (slot, default) in defaults {
            ports[slot].default = default;
        }

        assign_ids(plugin_uri, &mut ranges, &symbols, &indexes);
        let ids = Arc::new(ParamIds::new(ranges.iter().map(|range| range.id).collect()));
        store.check_deadline()?;
        Ok(Self {
            ports,
            ranges,
            ids,
            latency,
        })
    }

    /// Header included: what `buf-size:sequenceSize` advertises.  Without an
    /// atom port, the size a default buffer would have.
    pub(super) fn sequence_size(&self) -> u32 {
        let capacity = self
            .ports
            .iter()
            .filter(|port| port.kind == PortKind::Atom)
            .map(|port| port.capacity)
            .max()
            .unwrap_or(ATOM_CAPACITY);
        std::mem::size_of::<LV2_Atom_Sequence>() as u32 + capacity
    }
}

/// A hash of 0 becomes 1.  A collision falls back to the declared
/// `lv2:index`, then the next free id.
fn assign_ids(plugin_uri: &str, ranges: &mut [Lv2Range], symbols: &[String], indexes: &[u32]) {
    let mut used: Vec<u32> = Vec::with_capacity(ranges.len());
    for ((range, symbol), index) in ranges.iter_mut().zip(symbols).zip(indexes) {
        let mut id = symbol_id(symbol);
        if id == 0 {
            id = 1;
        }
        if used.contains(&id) {
            let fallback = (*index).max(1);
            eprintln!(
                "[plugins] two LV2 ports of {plugin_uri} hash to {id}; using the port index {fallback} for {symbol:?}"
            );
            id = fallback;
            while used.contains(&id) {
                id = id.wrapping_add(1).max(1);
            }
        }
        used.push(id);
        range.id = id;
    }
}

/// 32-bit FNV-1a.  Stable across builds, unlike `DefaultHasher`.
pub(super) fn symbol_id(symbol: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in symbol.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

pub(super) fn port_nodes(store: &TtlStore, plugin_uri: &str) -> Result<Vec<String>, String> {
    store.check_deadline()?;
    let nodes = store.iris(plugin_uri, LV2_PORT);
    if nodes.len() > MAX_PORTS {
        return Err(format!(
            "This LV2 plugin declares more than {MAX_PORTS} ports."
        ));
    }
    store.check_deadline()?;
    let mut seen = HashSet::new();
    Ok(nodes
        .into_iter()
        .filter(|node| seen.insert(node.clone()))
        .collect())
}

fn read_ports(store: &TtlStore, plugin_uri: &str) -> Result<(Vec<PortInfo>, Vec<String>), String> {
    let mut ports = Vec::new();
    for node in port_nodes(store, plugin_uri)? {
        store.check_deadline()?;
        let types = store.types(&node);
        let has = |kind: &str| types.iter().any(|declared| declared == kind);
        let symbol = store.literal(&node, LV2_SYMBOL).unwrap_or_default();
        let name = store
            .literal(&node, LV2_NAME)
            .unwrap_or_else(|| symbol.clone());
        let label = if name.trim().is_empty() {
            symbol.clone()
        } else {
            name
        };
        let Some(index) = store
            .literal(&node, LV2_INDEX)
            .and_then(|index| index.trim().parse::<u32>().ok())
        else {
            return Err(format!("The LV2 port {label:?} has no valid lv2:index."));
        };
        let input = has(LV2_INPUT_PORT);
        let output = has(LV2_OUTPUT_PORT);
        if input && output {
            return Err(format!(
                "The LV2 port {label:?} is declared as both an input and an output."
            ));
        }
        if !input && !output {
            return Err(format!(
                "The LV2 port {label:?} is neither an input nor an output."
            ));
        }
        let optional = has_property(store, &node, LV2_CONNECTION_OPTIONAL);
        let kind = if has(LV2_AUDIO_PORT) {
            PortKind::Audio
        } else if has(LV2_CONTROL_PORT) {
            PortKind::Control
        } else if has(ATOM_ATOM_PORT) {
            match unsupported_atom_type(store, &node) {
                None => PortKind::Atom,
                Some(_) if optional => PortKind::Other,
                Some(why) => {
                    return Err(format!(
                        "The LV2 atom port {label:?} {why}; RigWerk only connects atom:Sequence."
                    ));
                }
            }
        } else if has(LV2_CV_PORT) {
            if !optional {
                return Err(format!("This LV2 plugin needs the CV port {label:?}."));
            }
            PortKind::Cv
        } else if optional {
            PortKind::Other
        } else {
            return Err(format!(
                "The LV2 port {label:?} has no port type RigWerk can connect."
            ));
        };
        let capacity = if kind == PortKind::Atom {
            atom_capacity(store, &node, &label)?
        } else {
            0
        };
        ports.push((
            PortInfo {
                index,
                kind,
                input,
                side_chain: has_property(store, &node, LV2_IS_SIDE_CHAIN),
                capacity,
                default: 0.0,
            },
            node,
        ));
    }

    ports.sort_by_key(|(port, _)| port.index);
    if let Some(pair) = ports
        .windows(2)
        .find(|pair| pair[0].0.index == pair[1].0.index)
    {
        return Err(format!(
            "The LV2 plugin declares the port index {} twice.",
            pair[0].0.index
        ));
    }
    // A gap is harmless: the buffer slot is the position in this list and
    // `PortSlot::port` keeps the declared index for `connect_port`.
    let (ports, nodes) = ports.into_iter().unzip();
    store.check_deadline()?;
    Ok((ports, nodes))
}

/// `rsz:minimumSize` counts the whole buffer, header included, so a
/// capacity of that many bytes after the header satisfies it.
fn atom_capacity(store: &TtlStore, node: &str, label: &str) -> Result<u32, String> {
    let Some(text) = store.literal(node, RSZ_MINIMUM_SIZE) else {
        return Ok(ATOM_CAPACITY);
    };
    let minimum: u64 = text
        .trim()
        .parse()
        .map_err(|_| format!("The LV2 port {label:?} has an unreadable rsz:minimumSize."))?;
    if minimum > MAX_ATOM_BYTES {
        return Err(format!(
            "The LV2 port {label:?} asks for a buffer of more than {MAX_ATOM_BYTES} bytes."
        ));
    }
    Ok((minimum as u32).max(ATOM_CAPACITY))
}

/// A bound that cannot be read or is not finite is a load error.  The
/// audio thread only ever sees a finite, ordered range.
fn read_range(
    store: &TtlStore,
    node: &str,
    slot: usize,
    read_only: bool,
    sample_rate: u32,
    budget: &mut ParameterBudget,
) -> Result<Lv2Range, String> {
    let name = budget.string(
        store
            .literal_ref(node, LV2_NAME)
            .or_else(|| store.literal_ref(node, LV2_SYMBOL))
            .unwrap_or_default(),
    )?;
    let scale = if has_property(store, node, LV2_SAMPLE_RATE) {
        f64::from(sample_rate.max(1))
    } else {
        1.0
    };
    let mut min = parsed_bound(store, node, LV2_MINIMUM, scale, &name)?.unwrap_or(0.0);
    let mut max = parsed_bound(store, node, LV2_MAXIMUM, scale, &name)?.unwrap_or(1.0);
    if max < min {
        std::mem::swap(&mut min, &mut max);
    }
    let default = parsed_bound(store, node, LV2_DEFAULT, scale, &name)?
        .map_or(min, |default| default.clamp(min, max));
    let integer = has_property(store, node, LV2_INTEGER);
    let enumeration = has_property(store, node, LV2_ENUMERATION);
    let toggled = has_property(store, node, LV2_TOGGLED);
    let stepped = integer || enumeration || toggled;
    let step_count = if toggled {
        1
    } else if stepped {
        (max - min).round().max(0.0) as i32
    } else {
        0
    };
    Ok(Lv2Range {
        id: 0,
        slot,
        name,
        min,
        max,
        default,
        stepped,
        logarithmic: has_property(store, node, PPROPS_LOGARITHMIC),
        read_only,
        step_count,
        unit: unit_symbol(store, node, budget)?,
        // Scale points use the same units as the bounds, so a sample-rate
        // port scales them too.
        points: read_points(store, node, scale, budget)?,
    })
}

/// The unit node's `units:symbol` when the bundle states it, else the
/// conventional symbol.  Unit definitions are not part of a plugin bundle.
fn unit_symbol(
    store: &TtlStore,
    node: &str,
    budget: &mut ParameterBudget,
) -> Result<String, String> {
    let Some(unit) = store.iri(node, UNITS_UNIT) else {
        return Ok(String::new());
    };
    if let Some(symbol) = store
        .literal_ref(&unit, UNITS_SYMBOL)
        .filter(|symbol| !symbol.trim().is_empty())
    {
        return budget.string(symbol);
    }
    budget.string(match local_name(&unit) {
        "db" => "dB",
        "hz" => "Hz",
        "pc" => "%",
        other => other,
    })
}

fn read_points(
    store: &TtlStore,
    node: &str,
    scale: f64,
    budget: &mut ParameterBudget,
) -> Result<Vec<ScalePoint>, String> {
    store.check_deadline()?;
    let mut points = Vec::new();
    let nodes = store.iris(node, LV2_SCALE_POINT);
    let mut seen = HashSet::new();
    for point in &nodes {
        store.check_deadline()?;
        if !seen.insert(point.as_str()) {
            continue;
        }
        let Some(value) = store.literal_ref(point, RDF_VALUE).and_then(|value| {
            value
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
        }) else {
            continue;
        };
        let value = scaled(value, scale);
        if budget.points == 0 {
            return Err("The LV2 parameter metadata has too many scale points.".to_owned());
        }
        let label = budget.string(store.literal_ref(point, RDFS_LABEL).unwrap_or_default())?;
        budget.points -= 1;
        points.push(ScalePoint { value, label });
    }
    points.sort_by(|a, b| a.value.total_cmp(&b.value));
    store.check_deadline()?;
    Ok(points)
}

fn parsed_bound(
    store: &TtlStore,
    node: &str,
    predicate: &str,
    scale: f64,
    name: &str,
) -> Result<Option<f64>, String> {
    let Some(text) = store.literal(node, predicate) else {
        return Ok(None);
    };
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("The LV2 port {name:?} has an unreadable {predicate} value."))?;
    if !value.is_finite() {
        return Err(format!(
            "The LV2 port {name:?} has a non-finite {predicate} value."
        ));
    }
    Ok(Some(scaled(value, scale)))
}

/// lv2core: a control port is a single `float`.  An overflow at a high rate
/// must not become an infinity, and refusal never depends on the rate.
fn scaled(value: f64, scale: f64) -> f64 {
    let limit = f64::from(f32::MAX);
    (value * scale).clamp(-limit, limit)
}

fn is_latency_port(store: &TtlStore, node: &str) -> bool {
    store
        .iris(node, LV2_DESIGNATION)
        .iter()
        .any(|designation| designation == LV2_LATENCY)
        || has_property(store, node, LV2_REPORTS_LATENCY)
}

/// The spec writes `lv2:portProperty`.  The property IRI as a direct
/// predicate is accepted too: older bundles and some fixtures use it.
pub(super) fn has_property(store: &TtlStore, node: &str, property: &str) -> bool {
    store
        .iris(node, LV2_PORT_PROPERTY)
        .iter()
        .any(|declared| declared == property)
        || store
            .objects(node, property)
            .iter()
            .any(|value| !value.eq_ignore_ascii_case("false"))
}

/// `None` when the port lists `atom:Sequence`.  The atom spec forbids
/// connecting a port to a type it does not list, so a port that lists none
/// cannot be connected either.
fn unsupported_atom_type(store: &TtlStore, node: &str) -> Option<String> {
    let types = store.iris(node, ATOM_BUFFER_TYPE);
    if types.iter().any(|kind| kind == ATOM_SEQUENCE_IRI) {
        return None;
    }
    Some(if types.is_empty() {
        "declares no atom:bufferType".to_owned()
    } else {
        let listed: Vec<String> = types
            .iter()
            .map(|kind| format!("atom:{}", local_name(kind)))
            .collect();
        format!("only takes {}", listed.join(", "))
    })
}

fn missing_options(store: &TtlStore, plugin: &str) -> Vec<String> {
    store
        .iris(plugin, OPTS_REQUIRED_OPTION)
        .iter()
        .filter(|option| !SUPPLIED_OPTIONS.contains(&option.as_str()))
        .map(|option| format!("Needs the option {}", local_name(option)))
        .collect()
}

fn blocked_reason(uri: &str) -> String {
    match uri {
        BUF_SIZE_FIXED => "Needs a fixed block length".to_owned(),
        BUF_SIZE_POWER_OF_TWO => "Needs a power-of-two block length".to_owned(),
        LOG_LOG => "Needs log:log".to_owned(),
        STATE_MAKE_PATH => "Needs state:makePath".to_owned(),
        INSTANCE_ACCESS => "Needs instance-access".to_owned(),
        DATA_ACCESS => "Needs data-access".to_owned(),
        RESIZE_PORT => "Needs resize-port".to_owned(),
        other if other.starts_with(UI_PREFIX) => "Needs a plugin UI feature".to_owned(),
        other => format!("Requires {other}"),
    }
}

fn local_name(uri: &str) -> &str {
    uri.rsplit(['#', '/']).next().unwrap_or(uri)
}

/// Pointers into it never move: sized at load, and the `Vec` is never
/// resized.
#[derive(Debug)]
pub(super) enum Buffer {
    Audio(Vec<f32>),
    Control(Vec<f32>),
    Atom(AtomBuffer),
    Cv(Vec<f32>),
}

impl Buffer {
    fn data(&mut self) -> *mut c_void {
        match self {
            Buffer::Audio(samples) | Buffer::Control(samples) | Buffer::Cv(samples) => {
                samples.as_mut_ptr().cast()
            }
            Buffer::Atom(atom) => atom.sequence().cast(),
        }
    }
}

#[derive(Debug)]
pub(super) struct AtomBuffer {
    /// 8-byte aligned, so the header and every atom event inside are.
    /// Never resized.
    storage: Vec<u64>,
    capacity: u32,
}

impl AtomBuffer {
    fn new(capacity: u32) -> Self {
        let words = (std::mem::size_of::<LV2_Atom_Sequence>() + capacity as usize).div_ceil(8);
        Self {
            storage: vec![0; words],
            capacity,
        }
    }

    #[cfg(test)]
    pub(super) fn bytes(&self) -> usize {
        self.storage.len() * 8
    }

    pub(super) fn sequence(&mut self) -> *mut LV2_Atom_Sequence {
        self.storage.as_mut_ptr().cast()
    }

    /// What an output's `atom:Chunk` offers the plugin.
    fn body_space(&self) -> u32 {
        std::mem::size_of::<LV2_Atom_Sequence_Body>() as u32 + self.capacity
    }

    /// An input is an empty `atom:Sequence`, as `lv2_atom_sequence_clear`
    /// leaves it: its size is the body header's.  An output is an
    /// `atom:Chunk` sized to the space after its header.
    fn reset(&mut self, types: AtomTypes, input: bool) {
        let space = self.body_space();
        // SAFETY: the storage starts with a live sequence header followed by
        // `capacity` bytes, and `&mut self` means no block is using it.
        unsafe {
            let sequence = &mut *self.sequence();
            if input {
                sequence.atom.size = std::mem::size_of::<LV2_Atom_Sequence_Body>() as u32;
                sequence.atom.type_ = types.sequence;
                sequence.body.unit = 0;
                sequence.body.pad = 0;
            } else {
                sequence.atom.size = space;
                sequence.atom.type_ = types.chunk;
            }
        }
    }
}

pub(super) struct PortSlot {
    /// The index the plugin knows, for `connect_port`.  Not the buffer slot.
    pub(super) port: u32,
    pub(super) input: bool,
    /// False for an optional port this host has no buffer for.  It is
    /// connected to NULL.
    pub(super) connect: bool,
    pub(super) buffer: Buffer,
}

/// `Default` is the empty set a processor leaves when it hands its buffers
/// to the core.  A port's slot is its position here; `lv2:index` is
/// `PortSlot::port`, which differs when the indices have a gap.
#[derive(Default)]
pub(super) struct PortBuffers {
    pub(super) slots: Vec<PortSlot>,
    /// The first up to two audio inputs that are not side chains.
    pub(super) audio_inputs: Vec<usize>,
    pub(super) audio_outputs: Vec<usize>,
    pub(super) latency: Option<usize>,
    /// Mapped once at load, so the audio thread only stores them.
    types: AtomTypes,
}

#[derive(Clone, Copy, Default)]
struct AtomTypes {
    sequence: u32,
    chunk: u32,
}

impl PortBuffers {
    pub(super) fn new(table: &PortTable, block: usize) -> Self {
        let block = block.max(1);
        let mut slots = Vec::with_capacity(table.ports.len());
        let mut audio_inputs = Vec::new();
        let mut audio_outputs = Vec::new();
        for (slot, port) in table.ports.iter().enumerate() {
            let buffer = match port.kind {
                PortKind::Audio => {
                    // A side chain is auxiliary: silent in, ignored out.
                    if !port.side_chain {
                        if port.input {
                            audio_inputs.push(slot);
                        } else {
                            audio_outputs.push(slot);
                        }
                    }
                    Buffer::Audio(vec![0.0; block])
                }
                // Every control input starts at its default, a hidden one
                // included; the load then writes the restored values.
                PortKind::Control => Buffer::Control(vec![port.default; 1]),
                PortKind::Cv => Buffer::Cv(vec![0.0; block]),
                PortKind::Atom => Buffer::Atom(AtomBuffer::new(port.capacity)),
                // Connected to NULL: `lv2:connectionOptional` says the plugin
                // handles that.  The one-float slot keeps positions equal
                // to the port order; it is never read.
                PortKind::Other => Buffer::Cv(vec![0.0; 1]),
            };
            slots.push(PortSlot {
                port: port.index,
                input: port.input,
                connect: port.kind != PortKind::Other,
                buffer,
            });
        }
        audio_inputs.truncate(MAIN_CHANNELS);
        audio_outputs.truncate(MAIN_CHANNELS);
        Self {
            slots,
            audio_inputs,
            audio_outputs,
            latency: table.latency,
            types: AtomTypes {
                sequence: urid::global().map(ATOM_SEQUENCE),
                chunk: urid::global().map(ATOM_CHUNK),
            },
        }
    }

    /// Every declared port, NULL for one this host has no buffer for.  UI
    /// thread, at load, when no block is inside the plugin.
    pub(super) fn connect(&mut self, handle: LV2_Handle, descriptor: *const LV2_Descriptor) {
        // SAFETY: the loader passes a live descriptor from the module, which
        // the core keeps loaded for as long as the instance lives.
        let Some(connect) =
            (unsafe { descriptor.as_ref() }).and_then(|descriptor| descriptor.connect_port)
        else {
            return;
        };
        for slot in &mut self.slots {
            // The spec does not allow skipping `connect_port` for a declared
            // port, so an optional port with no buffer is connected to NULL.
            let data = if slot.connect {
                slot.buffer.data()
            } else {
                std::ptr::null_mut()
            };
            // SAFETY: `slot.port` is a port the bundle declares, and `data`
            // points at storage sized for its type or is NULL for an
            // optional port.
            unsafe { connect(handle, slot.port, data) };
        }
    }

    /// Auxiliary inputs and outputs past the main pair stay silent.  The
    /// plugin may write any output.
    pub(super) fn silence(&mut self, frames: usize) {
        for slot in &mut self.slots {
            match &mut slot.buffer {
                Buffer::Audio(samples) | Buffer::Cv(samples) => {
                    let end = frames.min(samples.len());
                    samples[..end].fill(0.0);
                }
                Buffer::Control(_) | Buffer::Atom(_) => {}
            }
        }
    }

    pub(super) fn copy_input(&mut self, left: &[f32], right: &[f32], frames: usize) {
        let Some(first) = self.audio_inputs.first().copied() else {
            return;
        };
        match self.audio_inputs.get(1).copied() {
            Some(second) => {
                if let Some(samples) = self.samples_mut(first) {
                    let frames = frames.min(samples.len()).min(left.len());
                    samples[..frames].copy_from_slice(&left[..frames]);
                }
                if let Some(samples) = self.samples_mut(second) {
                    let frames = frames.min(samples.len()).min(right.len());
                    samples[..frames].copy_from_slice(&right[..frames]);
                }
            }
            None => {
                let frames = frames.min(left.len()).min(right.len());
                if let Some(samples) = self.samples_mut(first) {
                    let frames = frames.min(samples.len());
                    for sample in 0..frames {
                        samples[sample] = 0.5 * (left[sample] + right[sample]);
                    }
                }
            }
        }
    }

    pub(super) fn copy_output(&mut self, left: &mut [f32], right: &mut [f32], frames: usize) {
        let Some(first) = self.audio_outputs.first().copied() else {
            return;
        };
        match self.audio_outputs.get(1).copied() {
            Some(second) => {
                if let Some(samples) = self.samples_mut(first) {
                    let frames = frames.min(samples.len()).min(left.len());
                    left[..frames].copy_from_slice(&samples[..frames]);
                }
                if let Some(samples) = self.samples_mut(second) {
                    let frames = frames.min(samples.len()).min(right.len());
                    right[..frames].copy_from_slice(&samples[..frames]);
                }
            }
            None => {
                let frames = frames.min(left.len()).min(right.len());
                if let Some(samples) = self.samples_mut(first) {
                    let frames = frames.min(samples.len());
                    left[..frames].copy_from_slice(&samples[..frames]);
                    right[..frames].copy_from_slice(&samples[..frames]);
                }
            }
        }
    }

    pub(super) fn reset_atoms(&mut self) {
        let types = self.types;
        for slot in &mut self.slots {
            if let Buffer::Atom(atom) = &mut slot.buffer {
                atom.reset(types, slot.input);
            }
        }
    }

    pub(super) fn control(&self, slot: usize) -> f32 {
        match self.slots.get(slot).map(|slot| &slot.buffer) {
            Some(Buffer::Control(samples)) => samples.first().copied().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub(super) fn set_control(&mut self, slot: usize, value: f32) {
        if let Some(Buffer::Control(samples)) =
            self.slots.get_mut(slot).map(|slot| &mut slot.buffer)
        {
            if let Some(sample) = samples.first_mut() {
                *sample = value;
            }
        }
    }

    pub(super) fn latency(&self) -> f32 {
        self.latency.map_or(0.0, |slot| self.control(slot))
    }

    fn samples_mut(&mut self, slot: usize) -> Option<&mut [f32]> {
        match &mut self.slots.get_mut(slot)?.buffer {
            Buffer::Audio(samples) | Buffer::Cv(samples) => Some(samples),
            Buffer::Control(_) | Buffer::Atom(_) => None,
        }
    }

    #[cfg(test)]
    pub(super) fn atom(&mut self, slot: usize) -> Option<*mut LV2_Atom_Sequence> {
        match &mut self.slots.get_mut(slot)?.buffer {
            Buffer::Atom(atom) => Some(atom.sequence()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
