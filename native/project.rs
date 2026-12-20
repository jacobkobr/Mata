#![forbid(unsafe_code)]
use crate::db::Result;
use std::{path::{Path,PathBuf},os::windows::fs::MetadataExt};
pub struct Project{root:PathBuf,pub paths:Vec<String>,pub name:String}
fn permitted(path:&Path)->bool{
 path.symlink_metadata().is_ok_and(|m|m.file_attributes()&0x400==0)&&
 path.file_name().and_then(|x|x.to_str()).is_some_and(|x|{
 let x=x.to_lowercase();!x.starts_with('.')&&!matches!(x.as_str(),"target"|"node_modules"|"dist"|"build"|"vendor"|"id_rsa"|"id_ed25519"|"credentials"|"secrets")&&![".key",".pem",".pfx",".p12",".env"].iter().any(|suffix|x.ends_with(suffix))
 })
}
impl Project{
 pub fn open(root:PathBuf)->Result<Self>{
 if !permitted(&root)||!root.is_dir(){return Err("Select a regular local project directory".into())}
 let name=root.file_name().unwrap_or_default().to_string_lossy().into_owned();
 let mut paths=Vec::new();
 for entry in ignore::WalkBuilder::new(&root).require_git(false).parents(false).git_global(false).follow_links(false).max_depth(Some(30)).filter_entry(|e|permitted(e.path())).build().flatten().take(20000){
 if entry.file_type().is_some_and(|t|t.is_file())&&entry.metadata().is_ok_and(|m|m.len()<=131072)&&let Ok(p)=entry.path().strip_prefix(&root)&&let Some(s)=p.to_str(){paths.push(s.replace('\\',"/"))}
 if paths.len()==2000{break}
 }
 paths.sort();Ok(Self{root,name,paths})
 }
 pub fn read(&self,path:&str)->Result<String>{
 if self.paths.binary_search_by(|s|s.as_str().cmp(path)).is_err(){return Err("Choose a listed file".into())}
 let file=self.root.join(path);
 if !permitted(&self.root)||!file.ancestors().take_while(|p|*p!=self.root).all(permitted){return Err("Path changed. Reopen the folder.".into())}
 crate::source::read(&file)
 }
}
#[test]fn explicit_selection_only(){
 let p=Project::open(std::env::current_dir().unwrap()).unwrap();
 assert!(p.read("Cargo.toml").is_ok());for bad in ["../Cargo.toml",".git","target/debug/mata.exe","C:/Windows/win.ini"]{assert!(p.read(bad).is_err())}
}