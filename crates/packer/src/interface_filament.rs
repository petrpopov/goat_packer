//! A colour selected for the interface is not necessarily a dedicated support material.
//! Use the ordinary roof model only with explicit evidence for every material slot.
use serde_json::Value;

pub(crate) fn ordinary_interface<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Option<u32> {
    let slot = match get("support_interface_filament")? {
        Value::String(s) => s.trim().parse::<u32>().ok()?,
        v => u32::try_from(v.as_u64()?).ok()?,
    };
    if slot == 0 {
        return None;
    }
    let materials = get("filament_type")?.as_array()?;
    let material = materials.first()?.as_str()?.trim();
    if slot as usize > materials.len()
        || !matches!(material, "PETG" | "PLA")
        || !materials
            .iter()
            .all(|m| m.as_str().map(str::trim) == Some(material))
        || get("filament_colour")?.as_array()?.len() != materials.len()
    {
        return None;
    }
    for key in ["filament_soluble", "filament_is_support"] {
        let flags = get(key)?.as_array()?;
        if flags.len() != materials.len()
            || !flags.iter().all(|flag| {
                matches!(flag.as_str(), Some("0" | "false"))
                    || flag.as_bool() == Some(false)
                    || flag.as_u64() == Some(0)
            })
        {
            return None;
        }
    }
    Some(slot)
}
