//! Verified GitHub Release ZIP runtime installer.
use serde::Deserialize;
use sha2::{Digest,Sha256};
use std::{collections::HashSet,fs::{self,File,OpenOptions},io::{Read,Write},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
use zip::ZipArchive;
const MAX_MANIFEST:u64=1024*1024;
const MAX_ARCHIVE:u64=2*1024*1024*1024;
const MAX_EXPANDED:u64=12*1024*1024*1024;
const MAX_ENTRIES:usize=50_000;
static NEXT:AtomicU64=AtomicU64::new(0);
#[derive(Debug,Deserialize)]
pub struct RuntimeArchiveManifest { pub schema_version:u32,pub minecraft_version:String,pub source_name:String,pub archive_asset:String,pub size_bytes:u64,pub sha256:String }
#[derive(Deserialize)] struct Release { assets:Vec<Asset> }
#[derive(Deserialize)] struct Asset { name:String,browser_download_url:String,size:u64 }
impl RuntimeArchiveManifest {
 pub fn validate(&self)->Result<(),String>{
  if self.schema_version!=1||self.minecraft_version!="26.3"{return Err("Expected runtime manifest schema 1 for Minecraft 26.3.".into())}
  if self.source_name.trim().is_empty()||self.source_name.len()>80{return Err("Invalid source name.".into())}
  if self.archive_asset.is_empty()||self.archive_asset.len()>128||self.archive_asset.contains('/')||self.archive_asset.contains('\\')||self.archive_asset.bytes().any(|b|b.is_ascii_control()){return Err("Invalid archive asset name.".into())}
  if self.size_bytes==0||self.size_bytes>MAX_ARCHIVE{return Err("Archive must be between 1 byte and 2 GiB.".into())}
  if self.sha256.len()!=64||!self.sha256.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Invalid archive SHA-256.".into())} Ok(())
 }
}
/// Installs the archive attached to a pinned public GitHub Release into <profile>/runtime.
pub fn install_github_release_runtime(owner:&str,repo:&str,tag:&str,manifest_name:&str,profile_dir:impl AsRef<Path>)->Result<u64,String>{
 for part in [owner,repo,tag]{if part.is_empty()||part.len()>100||part=="."||part==".."||!part.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b)){return Err("Invalid GitHub release coordinates.".into())}}
 if manifest_name.is_empty()||manifest_name.len()>128||manifest_name.contains('/')||manifest_name.contains('\\'){return Err("Invalid manifest asset name.".into())}
 let prefix=format!("https://github.com/{owner}/{repo}/releases/download/");
 let api=format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
 let response=ureq::get(&api).set("Accept","application/vnd.github+json").set("User-Agent","Horizon-iOS-Game-Downloader").call().map_err(|e|format!("GitHub release lookup: {e}"))?;
 let mut data=Vec::new();response.into_reader().take(MAX_MANIFEST+1).read_to_end(&mut data).map_err(|e|e.to_string())?;
 if data.len() as u64>MAX_MANIFEST{return Err("Release metadata too large.".into())}
 let release:Release=serde_json::from_slice(&data).map_err(|e|format!("Invalid release metadata: {e}"))?;
 let ma=asset(&release,manifest_name)?;if !ma.browser_download_url.starts_with(&prefix){return Err("Manifest URL is outside selected repository.".into())}
 let response=ureq::get(&ma.browser_download_url).set("User-Agent","Horizon-iOS-Game-Downloader").call().map_err(|e|e.to_string())?;
 let mut bytes=Vec::new();response.into_reader().take(MAX_MANIFEST+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
 if bytes.len() as u64>MAX_MANIFEST{return Err("Runtime manifest too large.".into())}
 let manifest:RuntimeArchiveManifest=serde_json::from_slice(&bytes).map_err(|e|format!("Invalid runtime manifest: {e}"))?;manifest.validate()?;
 let archive=asset(&release,&manifest.archive_asset)?;
 if archive.size!=manifest.size_bytes||!archive.browser_download_url.starts_with(&prefix){return Err("Archive asset does not match manifest.".into())}
 install_zip(&archive.browser_download_url,&manifest,profile_dir.as_ref())
}
fn asset<'a>(release:&'a Release,name:&str)->Result<&'a Asset,String>{let mut it=release.assets.iter().filter(|a|a.name==name);let a=it.next().ok_or_else(||format!("Release asset {name} missing."))?;if it.next().is_some(){return Err(format!("Duplicate release asset {name}."))}Ok(a)}
fn install_zip(url:&str,m:&RuntimeArchiveManifest,profile:&Path)->Result<u64,String>{
 fs::create_dir_all(profile).map_err(|e|e.to_string())?;let root=fs::canonicalize(profile).map_err(|e|e.to_string())?;let id=NEXT.fetch_add(1,Ordering::Relaxed);
 let zip_path=root.join(format!(".runtime-{id}.zip.part"));let stage=root.join(format!(".runtime-{id}.staging"));let target=root.join("runtime");let backup=root.join(format!(".runtime-{id}.backup"));
 let result=(||{
  let response=ureq::get(url).set("Accept","application/octet-stream").set("User-Agent","Horizon-iOS-Game-Downloader").call().map_err(|e|format!("Archive download: {e}"))?;
  if let Some(n)=response.header("Content-Length"){if n.parse::<u64>().ok().is_some_and(|n|n!=m.size_bytes){return Err("Archive Content-Length mismatch.".into())}}
  let mut input=response.into_reader();let mut out=OpenOptions::new().write(true).create_new(true).open(&zip_path).map_err(|e|e.to_string())?;let mut hash=Sha256::new();let mut total=0u64;let mut buf=[0u8;131072];
  loop{let n=input.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}total+=n as u64;if total>m.size_bytes{return Err("Archive exceeds declared size.".into())}hash.update(&buf[..n]);out.write_all(&buf[..n]).map_err(|e|e.to_string())?}
  out.sync_all().map_err(|e|e.to_string())?;drop(out);if total!=m.size_bytes{return Err("Archive size mismatch.".into())}if !format!("{:x}",hash.finalize()).eq_ignore_ascii_case(&m.sha256){return Err("Archive SHA-256 mismatch.".into())}
  fs::create_dir(&stage).map_err(|e|e.to_string())?;extract(&zip_path,&stage)?;
  if fs::symlink_metadata(&target).is_ok_and(|x|x.file_type().is_symlink()){return Err("Refusing symlinked runtime target.".into())}
  let existed=target.exists();if existed{fs::rename(&target,&backup).map_err(|e|e.to_string())?}
  if let Err(e)=fs::rename(&stage,&target){if existed{let _=fs::rename(&backup,&target);}return Err(format!("Publish runtime: {e}"))}
  if existed{let _=fs::remove_dir_all(&backup);}Ok(total)
 })();
 let _=fs::remove_file(zip_path);let _=fs::remove_dir_all(stage);if result.is_err(){let _=fs::remove_dir_all(backup);}result
}
fn extract(zip_path:&Path,dest:&Path)->Result<(),String>{
 let file=File::open(zip_path).map_err(|e|e.to_string())?;let mut zip=ZipArchive::new(file).map_err(|e|format!("Invalid ZIP: {e}"))?;
 if zip.is_empty()||zip.len()>MAX_ENTRIES{return Err("Invalid ZIP entry count.".into())}
 let mut seen=HashSet::new();let mut expanded=0u64;let mut buf=[0u8;65536];
 for i in 0..zip.len(){let mut e=zip.by_index(i).map_err(|e|e.to_string())?;let rel=e.enclosed_name().ok_or("Unsafe ZIP path.")?.to_path_buf();if rel.as_os_str().is_empty(){return Err("Empty ZIP path.".into())}
  if !seen.insert(rel.to_string_lossy().to_lowercase()){return Err("Duplicate ZIP destination.".into())}
  if e.unix_mode().is_some_and(|m|m&0o170000==0o120000){return Err("ZIP symlinks are forbidden.".into())}
  expanded=expanded.saturating_add(e.size());if expanded>MAX_EXPANDED{return Err("ZIP expanded size exceeds 12 GiB.".into())}
  let path=dest.join(rel);if e.is_dir(){fs::create_dir_all(path).map_err(|e|e.to_string())?;continue}
  fs::create_dir_all(path.parent().ok_or("ZIP entry has no parent.")?).map_err(|e|e.to_string())?;
  let mut out=OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;let mut copied=0u64;
  loop{let n=e.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}copied+=n as u64;if copied>e.size(){return Err("ZIP entry exceeds declared size.".into())}out.write_all(&buf[..n]).map_err(|e|e.to_string())?}
  if copied!=e.size(){return Err("ZIP entry size mismatch.".into())}out.sync_all().map_err(|e|e.to_string())?;
 }Ok(())
}
#[cfg(test)] mod tests{use super::*;fn m()->RuntimeArchiveManifest{RuntimeArchiveManifest{schema_version:1,minecraft_version:"26.3".into(),source_name:"Beb3ix".into(),archive_asset:"minecraft-26.3-runtime.zip".into(),size_bytes:12,sha256:"a".repeat(64)}}#[test]fn accepts_manifest(){assert!(m().validate().is_ok())}#[test]fn rejects_bad_version(){let mut x=m();x.minecraft_version="1.20".into();assert!(x.validate().is_err())}#[test]fn rejects_bad_hash(){let mut x=m();x.sha256="no".into();assert!(x.validate().is_err())}#[test]fn rejects_oversized_archive(){let mut x=m();x.size_bytes=MAX_ARCHIVE+1;assert!(x.validate().is_err())}#[test]fn rejects_path_like_asset(){let mut x=m();x.archive_asset="../x.zip".into();assert!(x.validate().is_err())}}
