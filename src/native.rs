//! Load native dependencies once from an explicit path, a local distribution, or the system.
use anyhow::{bail, Result};
use libloading::Library;
use std::{
    env,
    path::{Path, PathBuf},
};

pub fn library(name: &str) -> Result<Library> {
    let key = format!("YARD_{}_LIB", name.to_ascii_uppercase());
    let mut paths = vec![];
    if let Some(path) = env::var_os(&key) {
        let file = PathBuf::from(path);
        anyhow::ensure!(file.is_absolute(), "{key} must be an absolute path");
        paths.push(file);
    } else {
        #[cfg(windows)]
        {
            let mut roots: Vec<_> = env::var_os("CONDA_PREFIX")
                .map(PathBuf::from)
                .into_iter()
                .collect();
            if let Some(home) = env::var_os("USERPROFILE") {
                roots.push(PathBuf::from(home).join("anaconda3"))
            }
            for root in roots {
                let packages = root.join("Lib/site-packages");
                if name == "geos" {
                    paths.push(root.join("Library/bin/geos_c.dll"));
                    for ent in std::fs::read_dir(packages.join("shapely.libs"))
                        .into_iter()
                        .flatten()
                        .flatten()
                    {
                        let f = ent.file_name();
                        let f = f.to_string_lossy();
                        if f.starts_with("geos_c-") && f.ends_with(".dll") {
                            paths.push(ent.path());
                        }
                    }
                } else {
                    paths.push(packages.join("ortools/.libs/ortools.dll"))
                }
            }
            paths.push(PathBuf::from(if name == "geos" {
                "geos_c.dll"
            } else {
                "ortools.dll"
            }));
        }
        #[cfg(not(windows))]
        for suffix in ["so", "dylib"] {
            paths.push(PathBuf::from(format!(
                "lib{}.{suffix}",
                if name == "geos" { "geos_c" } else { "ortools" }
            )));
        }
    }
    let mut last = String::new();
    for f in paths {
        if f.is_absolute() && !f.is_file() {
            continue;
        }
        let f = if f.is_absolute() {
            f.canonicalize()?
        } else {
            f
        };
        match open(&f) {
            Ok(lib) => return Ok(lib),
            Err(e) => last.push_str(&format!("{}: {e:?} ", f.display())),
        }
    }
    bail!("Cannot load {name}. Set {key} to its absolute library path. {last}")
}
fn open(path: &Path) -> Result<Library> {
    // Load dependent DLLs from the same installation without changing the process PATH.
    #[cfg(windows)]
    {
        let flags = if path.is_absolute() { 0x1100 } else { 0x1000 };
        Ok(unsafe { libloading::os::windows::Library::load_with_flags(path, flags)? }.into())
    }
    #[cfg(not(windows))]
    {
        Ok(unsafe { Library::new(path)? })
    }
}
