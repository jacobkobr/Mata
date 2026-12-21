import {stat} from 'node:fs/promises'
const timestamp=async name=>(await stat(new URL(name,import.meta.url)).catch(()=>null))?.mtimeMs??0
const inputs=await Promise.all(['renderers.mjs','bundle.mjs','notices.mjs','crate-notices.json','package-lock.json','../Cargo.lock','../web/assets/OpenCode-LICENSE.txt'].map(timestamp))
const assets=await Promise.all(['renderers.js','renderers.css','THIRD_PARTY.txt'].map(s=>timestamp('../web/vendor/'+s)))
if(Math.max(...inputs)>Math.min(...assets))await import('./bundle.mjs')
