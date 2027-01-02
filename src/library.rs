//! Hosted preflight for canonical source paths. This reads build-time
//! metadata only. The loader must supply the declared capabilities and
//! verify actual compiler/linker imports before executing untrusted code.
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer { Core, Alloc, Std, Actor }
use Layer::*;

impl Layer {
    pub fn allows(self, dependency: Layer) -> bool {
        match self {
            Core => dependency == Core,
            Alloc => matches!(dependency,Core | Alloc),
            Std => matches!(dependency,Core | Alloc | Std),
            Actor => matches!(dependency,Core | Alloc | Actor),
        }
    }
}

/// Additional grants are opt-in. Existing Profile literals keep their meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Filesystem, Network, Process, Clock, Scheduler, Ffi, ActorRuntime, Atomic, Mmio,
}

fn extra(layer: Layer, name: &str) -> Option<Capability> {
    use Capability::*;
    Some(match (layer,name) {
        (Std,"os.fs") => Filesystem,
        (Std,"os.net") => Network,
        (Std,"os.process") => Process,
        (Std,"os.clock") => Clock,
        (Std,"host.scheduler") => Scheduler,
        (Std,"host.ffi") => Ffi,
        (Actor,"actor.runtime") => ActorRuntime,
        (Core | Alloc,"target.atomic") => Atomic,
        (Core | Alloc,"target.mmio") => Mmio,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub layer: Layer,
    pub supplied_allocator: bool,
    pub stdio: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied { UnknownUnit, UpwardImport, Allocator, Stdio, Missing(Capability), UnknownCapability, Cycle }

type Unit = (&'static str, Layer, &'static [&'static str], &'static [&'static str]);
include!("library_units.rs");

impl Profile {
    pub fn admit(&self, root: &str) -> Result<(), Denied> {
        self.admit_with(root, &[])
    }

    pub fn admit_with(&self, root: &str, grants: &[Capability]) -> Result<(), Denied> {
        self.visit(root, self.layer, grants, &mut BTreeSet::new())
    }

    fn visit(&self, name: &str, ceiling: Layer, grants: &[Capability], stack: &mut BTreeSet<&'static str>) -> Result<(), Denied> {
        let &(path, layer, imports, capabilities) = UNITS.iter()
            .find(|u| u.0 == name).ok_or(Denied::UnknownUnit)?;
        if !ceiling.allows(layer) { return Err(Denied::UpwardImport); }
        if !stack.insert(path) { return Err(Denied::Cycle); }
        for cap in capabilities {
            match *cap {
                "pure" => (),
                "allocator" if layer != Core && self.supplied_allocator => (),
                "allocator" => return Err(Denied::Allocator),
                "os.stdio" if layer == Std && self.stdio => (),
                "os.stdio" => return Err(Denied::Stdio),
                name => {
                    let required = extra(layer,name).ok_or(Denied::UnknownCapability)?;
                    if !grants.contains(&required) { return Err(Denied::Missing(required)); }
                }
            }
        }
        for dep in imports { self.visit(dep, layer, grants, stack)?; }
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
        let full = Profile { layer, ..host };
        full.admit_with(path, &[Capability::Filesystem, Capability::Process, Capability::Scheduler]).unwrap();
    }
    let core = Profile { layer: Core, supplied_allocator: false, stdio: false };
    core.admit("stdlib/core/shard_route.atto").unwrap();
    assert_eq!(core.admit("stdlib/alloc/arena.atto"), Err(Denied::UpwardImport));
    let alloc = Profile { layer: Alloc, supplied_allocator: true, stdio: false };
    alloc.admit("stdlib/alloc/arena.atto").unwrap();
    alloc.admit("stdlib/core/net/udp.atto").unwrap();
    assert_eq!(alloc.admit("stdlib/std/env.atto"), Err(Denied::UpwardImport));
    let restricted = Profile { layer: Std, ..core };
    assert_eq!(restricted.admit("stdlib/std/io.atto"), Err(Denied::Stdio));
    assert_eq!(restricted.admit("stdlib/std/policy/io.atto"), Err(Denied::Allocator));
    assert_eq!(host.admit("stdlib/std/byte_ops.atto"), Err(Denied::UnknownUnit));
    core.admit("stdlib/core/byte_ops.atto").unwrap();
    let actor = Profile { layer:Actor, ..host };
    actor.admit("stdlib/actor/deployment.atto").unwrap();
    assert_eq!(actor.admit("stdlib/std/io.atto"), Err(Denied::UpwardImport));
    assert_eq!(host.admit("stdlib/actor/policy.atto"), Err(Denied::UpwardImport));
    use Capability::*;
    for (path,cap) in [("stdlib/std/distributed/transaction.atto",Filesystem),
                       ("stdlib/std/env.atto",Process),("stdlib/std/observable.atto",Scheduler)] {
        assert_eq!(host.admit(path),Err(Denied::Missing(cap)));
        host.admit_with(path,&[cap]).unwrap();
        assert_eq!(restricted.admit_with(path,&[cap]),Err(Denied::Allocator));
    }
    for layer in [Core,Alloc,Actor] {
        assert_eq!(extra(layer,"os.fs"),None);
        assert_eq!(extra(layer,"host.scheduler"),None);
    }
    assert_eq!(extra(Std,"actor.runtime"),None);
    assert_eq!(extra(Actor,"actor.runtime"),Some(ActorRuntime));
    assert_eq!(host.admit("stdlib/core/../std/io.atto"), Err(Denied::UnknownUnit));
}
