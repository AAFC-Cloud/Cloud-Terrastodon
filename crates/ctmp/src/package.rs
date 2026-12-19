use crate::Manifest;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use object::LittleEndian;
use object::read::ReadCache;
use object::read::ReadRef;
use object::read::pe::PeFile64;
use sha2::Digest;
use sha2::Sha256;
use std::fs;
use std::path::Path;

const RCDATA: u32 = 10;
const CTMP: u32 = 0x4354;

pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn file_digest(path: &Path) -> Result<String> {
    hash_file(path, |_| {})
}

fn hash_file(path: &Path, mut progress: impl FnMut(u64)) -> Result<String> {
    use std::io::Read;
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(path)?;
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hasher.update(&buffer[..size]);
        progress(size as u64);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

impl Manifest {
    /// Read PE section bytes directly. A candidate never enters the OS loader.
    pub fn inspect(image: &[u8]) -> Result<Self> {
        Self::inspect_image(image)
    }

    /// Fetch the PE headers and resource section on demand.
    pub fn inspect_file(path: &Path) -> Result<Self> {
        Self::inspect_image(&ReadCache::new(fs::File::open(path)?))
    }

    fn inspect_image<'a>(image: impl ReadRef<'a>) -> Result<Self> {
        let file = PeFile64::parse(image)?;
        let sections = file.section_table();
        let resources = file
            .data_directories()
            .resource_directory(image, &sections)?
            .ok_or_else(|| eyre!("missing PE resource directory"))?;
        let mut table = resources.root()?;
        for id in [RCDATA, CTMP] {
            let mut matches = table
                .entries
                .iter()
                .filter(|e| e.name_or_id.get(LittleEndian) == id);
            let entry = matches
                .next()
                .ok_or_else(|| eyre!("missing CTMP resource"))?;
            ensure!(matches.next().is_none(), "ambiguous CTMP resource");
            table = entry
                .data(resources)?
                .table()
                .ok_or_else(|| eyre!("invalid CTMP resource directory"))?;
        }
        let [entry] = table.entries else {
            eyre::bail!("expected a single neutral CTMP resource");
        };
        ensure!(
            entry.name_or_id.get(LittleEndian) == 0,
            "unexpected CTMP language"
        );
        let data = entry
            .data(resources)?
            .data()
            .ok_or_else(|| eyre!("invalid CTMP data entry"))?;
        let bytes = sections
            .pe_data_at(image, data.offset_to_data.get(LittleEndian))
            .and_then(|bytes| bytes.get(..data.size.get(LittleEndian) as usize))
            .ok_or_else(|| eyre!("invalid CTMP resource bounds"))?;
        Self::decode(bytes)
    }

    pub fn verify_dependencies(&self, directory: &Path) -> Result<()> {
        self.verify_dependencies_with_progress(directory, |_, _, _| {})
    }

    pub fn verify_dependencies_with_progress(
        &self,
        directory: &Path,
        mut report: impl FnMut(&str, u64, bool),
    ) -> Result<()> {
        self.validate()?;
        for (file, expected) in &self.dependencies {
            let path = directory.join(file);
            let hash = hash_file(&path, |count| report(file, count, false))
                .wrap_err_with(|| format!("checking {}", path.display()))?;
            ensure!(&hash == expected, "changed dependency {file}");
            report(file, 0, true);
        }
        Ok(())
    }

    /// Write only to an unsigned staging artifact supplied by the builder.
    #[cfg(windows)]
    pub fn embed(&self, path: &Path) -> Result<()> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::BeginUpdateResourceW;
        use windows_sys::Win32::System::LibraryLoader::EndUpdateResourceW;
        use windows_sys::Win32::System::LibraryLoader::UpdateResourceW;

        let encoded = self.encode()?;
        ensure!(encoded.len() <= 8 * 1024 * 1024, "oversized CTMP resource");
        let mut wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
        ensure!(!wide.contains(&0), "embedded NUL in staging path");
        wide.push(0);
        // SAFETY: wide is NUL terminated, the numeric IDs are MAKEINTRESOURCE
        // values and encoded remains alive through the update. Every opened
        // update is ended once, discarding changes on failure.
        unsafe {
            let handle = BeginUpdateResourceW(wide.as_ptr(), 0);
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            let success = UpdateResourceW(
                handle,
                RCDATA as *const u16,
                CTMP as *const u16,
                0,
                encoded.as_ptr().cast(),
                encoded.len() as u32,
            );
            if success == 0 {
                let error = std::io::Error::last_os_error();
                EndUpdateResourceW(handle, 1);
                return Err(error.into());
            }
            if EndUpdateResourceW(handle, 0) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        ensure!(
            Self::inspect_file(path)? == *self,
            "embedded contract differs from export"
        );
        Ok(())
    }
}
