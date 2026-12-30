//! Hosted preflight for canonical source paths. This reads build-time
//! metadata only. The loader must supply the declared capabilities and
//! verify actual compiler/linker imports before executing untrusted code.
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer { Core, Alloc, Std }
use Layer::*;

#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub layer: Layer,
    pub supplied_allocator: bool,
    pub stdio: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied { UnknownUnit, UpwardImport, Allocator, Stdio, UnknownCapability, Cycle }

type Unit = (&'static str, Layer, &'static [&'static str], &'static [&'static str]);
include!("library_units.rs");

impl Profile {
    pub fn admit(&self, root: &str) -> Result<(), Denied> {
        self.visit(root, self.layer, &mut BTreeSet::new())
    }

    fn visit(&self, name: &str, ceiling: Layer, stack: &mut BTreeSet<&'static str>) -> Result<(), Denied> {
        let &(path, layer, imports, capabilities) = UNITS.iter()
            .find(|u| u.0 == name).ok_or(Denied::UnknownUnit)?;
        if layer > ceiling { return Err(Denied::UpwardImport); }
        if !stack.insert(path) { return Err(Denied::Cycle); }
        for cap in capabilities {
            match *cap {
                "pure" => (),
                "allocator" if layer >= Alloc && self.supplied_allocator => (),
                "allocator" => return Err(Denied::Allocator),
                "os.stdio" if layer == Std && self.stdio => (),
                "os.stdio" => return Err(Denied::Stdio),
                _ => return Err(Denied::UnknownCapability),
            }
        }
        for dep in imports { self.visit(dep, layer, stack)?; }
        stack.remove(path);
        Ok(())
    }
}

#[test]
fn canonical_inventory_and_transitive_capabilities() {
    let inventory: serde_json::Value = serde_json::from_str(
        include_str!("../tests/data/library-layers-v1.json")).unwrap();
    let entries = inventory["sources"].as_array().unwrap();
    assert_eq!(entries.len(), UNITS.len());
    let mut paths = BTreeSet::new();
    let host = Profile { layer: Std, supplied_allocator: true, stdio: true };
    for (&(path, layer, imports, caps), entry) in UNITS.iter().zip(entries) {
        assert!(paths.insert(path));
        assert_eq!(entry["path"], path);
        assert_eq!(entry["layer"], format!("{layer:?}").to_lowercase());
        assert_eq!(entry["imports"], serde_json::json!(imports));
        assert_eq!(entry["capabilities"], serde_json::json!(caps));
        host.admit(path).unwrap();
    }
    let core = Profile { layer: Core, supplied_allocator: false, stdio: false };
    core.admit("stdlib/core/shard_route.atto").unwrap();
    assert_eq!(core.admit("stdlib/alloc/arena.atto"), Err(Denied::UpwardImport));
    let alloc = Profile { layer: Alloc, supplied_allocator: true, stdio: false };
    alloc.admit("stdlib/alloc/arena.atto").unwrap();
    assert_eq!(alloc.admit("stdlib/std/net/udp.atto"), Err(Denied::UpwardImport));
    let restricted = Profile { layer: Std, ..core };
    assert_eq!(restricted.admit("stdlib/std/io.atto"), Err(Denied::Stdio));
    assert_eq!(restricted.admit("stdlib/std/byte_ops.atto"), Err(Denied::Allocator));
    assert_eq!(host.admit("stdlib/core/../std/io.atto"), Err(Denied::UnknownUnit));
}
