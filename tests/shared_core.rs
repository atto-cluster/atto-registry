use atto_registry::shard_route::*;
use wasmtime::{Engine, Module, Instance, Store};
const UNIT: &str = include_str!("data/shard_route.atto");

fn guest(engine: &Engine, expression: &str) -> i64 {
    let source = format!("{UNIT}\npub fnc main() -> int {{ return {expression}; }}\n");
    let bytes = atto_compiler::compile(&source).unwrap();
    let module = Module::new(engine,bytes).unwrap();
    assert_eq!(module.imports().count(),0);
    let mut store = Store::new(engine,());
    let instance = Instance::new(&mut store,&module,&[]).unwrap();
    instance.get_typed_func::<(),i64>(&mut store,"main").unwrap().call(&mut store,()).unwrap()
}

#[test]
fn shared_core_projection_matches_conformance_and_guest() {
    let engine = Engine::default();
    let corpus: serde_json::Value = serde_json::from_str(include_str!("data/shard-index.json")).unwrap();
    let counts = corpus["counts"].as_array().unwrap();
    assert_eq!(counts.len(),12);
    let cases = corpus["vectors"].as_array().unwrap();
    assert_eq!(cases.len(),13);
    for vector in cases {
        let hex = vector["sha256"].as_str().unwrap();
        assert_eq!(hex.len(),64);
        let digest = std::array::from_fn(|i| u8::from_str_radix(&hex[2*i..2*i+2],16).unwrap());
        let words = digest.chunks_exact(4).map(|w| u32::from_be_bytes(w.try_into().unwrap()).to_string())
            .collect::<Vec<_>>().join(", ");
        for (i,count) in counts.iter().enumerate() {
            let c = count.as_i64().unwrap();
            let expected = vector["indices"][i].as_i64().unwrap();
            assert_eq!(shard_index_v1(c,&digest),expected);
            assert_eq!(guest(&engine,&format!("shard_index_v1({c}, {words})")),expected);
        }
    }
}

#[test]
fn shared_core_invalid_inputs_fail_closed() {
    let engine = Engine::default();
    for (r,w,c) in [(0,0,0),(0,0,2147483648),(2,0,2),(-1,1,3),(0,-1,1),(0,4294967296,7)] {
        assert_eq!(shard_index_fold_word_v1(r,w,c),-1);
        assert_eq!(guest(&engine,&format!("shard_index_fold_word_v1({r}, {w}, {c})")),-1);
    }
    assert!(!shard_placement_accepts(0,0));
    assert!(!shard_placement_accepts(5,6));
    assert!(shard_placement_accepts(5,5));
}
