use equipment_newtype_core::pack::Pack;
use std::{env, fs};

fn main() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("usage: compile INPUT.json OUTPUT.ntc".into());
    };
    let bytes = fs::read(input).map_err(|e| e.to_string())?;
    let pack = Pack::compile(&bytes).map_err(|e| format!("{input:?}: {e}"))?;
    let data = pack.encode()?;
    fs::write(output, &data).map_err(|e| e.to_string())?;
    println!(
        "{} v{}, {} equipment, {} recipes, {} bytes",
        pack.manifest.namespace,
        pack.manifest.version,
        pack.definitions.equipment.len(),
        pack.definitions.recipes.len(),
        data.len()
    );
    Ok(())
}
