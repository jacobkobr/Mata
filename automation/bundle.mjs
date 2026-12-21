import {build} from 'esbuild'
import {fileURLToPath} from 'node:url'
import {resolve} from 'node:path'
import {readFile,writeFile} from 'node:fs/promises'
const root=fileURLToPath(new URL('.',import.meta.url))
const result=await build({absWorkingDir:root,entryPoints:['renderers.mjs'],bundle:true,minify:true,format:'iife',metafile:true,legalComments:'eof',outfile:'../web/vendor/renderers.js'})
const pkgs=new Set()
for(const path of Object.keys(result.metafile.inputs)){
 if(!path.startsWith('node_modules/'))continue
 const names=path.slice(13).split('/')
 pkgs.add(names.slice(0,names[0].startsWith('@')?2:1).join('/'))
}
const {notices:collect}=await import('./notices.mjs')
let notices=await collect()+'\n\n'
for(const name of [...pkgs].sort()){
 const dir=resolve(root,'node_modules',name)
 const p=JSON.parse(await readFile(resolve(dir,'package.json'),'utf8'))
 let license
 for(const filename of ['LICENSE','LICENSE.md','LICENSE.txt','LICENSE-MIT','license']){
  try{license=await readFile(resolve(dir,filename),'utf8');break}catch{}
 }
 if(!license)throw Error('Missing notice for '+name)
 notices+=name+' '+p.version+'\n'+license+'\n\n'
}
await writeFile(resolve(root,'../web/vendor/THIRD_PARTY.txt'),notices)
