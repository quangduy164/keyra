use super::*;

fn object(name: &str) -> Result<IDispatch> {
    unsafe {
        CoCreateInstance(
            &CLSIDFromProgID(PCWSTR(crate::wide(name).as_ptr()))?,
            None,
            CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
        )
    }
}

// Automation passes arguments in reverse order. Only fixed member names from
// the program are used here, never commands or expressions supplied by users.
fn call(obj: &IDispatch, member: &str, args: &mut [VARIANT]) -> Result<VARIANT> {
    let name = crate::wide(member);
    let mut id = 0;
    args.reverse();
    let params = DISPPARAMS {
        rgvarg: args.as_mut_ptr(),
        cArgs: args.len() as u32,
        ..Default::default()
    };
    let mut value = VARIANT::default();
    unsafe {
        obj.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0x400, &mut id)?;
        obj.Invoke(
            id,
            &GUID::zeroed(),
            0x400,
            DISPATCH_METHOD | DISPATCH_PROPERTYGET,
            &params,
            Some(&mut value),
            None,
            None,
        )?;
    }
    Ok(value)
}
fn string(v: VARIANT) -> Option<String> {
    // SAFETY: check the discriminant and copy before VARIANT releases its BSTR.
    unsafe {
        let data = &v.Anonymous.Anonymous;
        (data.vt == VT_BSTR).then(|| data.Anonymous.bstrVal.to_string())
    }
}
pub(super) fn apps() -> Result<Vec<Item>> {
    let shell = object("Shell.Application")?;
    let folder = IDispatch::try_from(&call(
        &shell,
        "NameSpace",
        &mut ["shell:AppsFolder".into()],
    )?)?;
    let items = IDispatch::try_from(&call(&folder, "Items", &mut [])?)?;
    let count = i32::try_from(&call(&items, "Count", &mut [])?)?;
    let mut out = Vec::new();
    for i in 0..count {
        let Ok(item) = call(&items, "Item", &mut [i.into()]).and_then(|v| IDispatch::try_from(&v))
        else {
            continue;
        };
        let Some(name) = call(&item, "Name", &mut []).ok().and_then(string) else {
            continue;
        };
        let Some(id) = call(&item, "Path", &mut []).ok().and_then(string) else {
            continue;
        };
        if !name.is_empty() && !id.is_empty() {
            let executable = call(
                &item,
                "ExtendedProperty",
                &mut ["System.Link.TargetParsingPath".into()],
            )
            .ok()
            .and_then(string)
            .filter(|p| Path::new(p).is_absolute() && p.to_ascii_lowercase().ends_with(".exe"));
            let mut entry =
                Entry::indexed(name, format!("shell:AppsFolder\\{id}"), true, executable);
            if id.contains('!') {
                let property = |key: &str| {
                    call(&item, "ExtendedProperty", &mut [key.into()])
                        .ok()
                        .and_then(string)
                };
                if let Some(root) = property("System.AppUserModel.PackageInstallPath")
                    && Path::new(&root).is_absolute()
                    && let Some(logo) = property("System.Tile.SmallLogoPath")
                    && !logo.is_empty()
                    && Path::new(&logo)
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                {
                    std::sync::Arc::make_mut(&mut entry).logo = Some(Path::new(&root).join(logo));
                }
            }
            out.push(entry);
        }
    }
    let local = data_path("aliases.txt")
        .and_then(fs::read_to_string)
        .unwrap_or_default();
    apply_aliases(&mut out, &aliases(&local));
    Ok(out)
}
