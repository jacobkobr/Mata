import {chromium} from 'playwright'
import {spawn,execFileSync} from 'node:child_process'
import {mkdir,mkdtemp,readFile,writeFile} from 'node:fs/promises'
import {resolve,extname} from 'node:path'
import {createInterface} from 'node:readline'
import {fileURLToPath} from 'node:url'
import assert from 'node:assert/strict'
process.chdir(fileURLToPath(new URL('.',import.meta.url)))
await mkdir('results',{recursive:true})
const profile=await mkdtemp(resolve('../target/visual-'))
const browser=await chromium.launch()
async function open(project){
 const page=await browser.newPage({viewport:{width:1220,height:810}})
 page.setDefaultTimeout(12000)
 page.on('pageerror',e=>console.error('app error',e))
 page.on('console',msg=>{if(msg.type()==='error') console.error(msg.text())})
 const proc=spawn(resolve('../target/workbench/mata.exe'),['--visual-harness'],{env:{...process.env,MATA_PROFILE:profile,...(project?{MATA_PROJECT:project}:{})},windowsHide:true})
 proc.stderr.pipe(process.stderr)
 let connected
 const ready=new Promise(r=>connected=r)
 const output=createInterface({input:proc.stdout})
 output.on('line',async value=>{await ready;const turn=JSON.parse(value).Ok?.messages?.at(-1);if(turn&&turn.answer.length<16)console.log(turn.state,turn.answer.length);if(!page.isClosed())await page.evaluate(v=>window.receive(v),value).catch(()=>{})})
 await page.exposeFunction('ready',connected)
 await page.exposeFunction('mataDispatch',s=>proc.stdin.write(s+'\n'))
 await page.addInitScript(()=>{window.mataConnect=callback=>{window.receive=callback;window.ready()}})
 await page.route('**/*',async route=>{
 const u=new URL(route.request().url())
 if(u.origin!=='http://localhost')return route.abort()
 const file=resolve('../web/dist','.'+(u.pathname==='/'?'/index.html':u.pathname))
 if(!file.startsWith(resolve('../web/dist')+'\\'))return route.abort()
 try{await route.fulfill({body:await readFile(file),contentType:({'.html':'text/html','.js':'text/javascript','.css':'text/css','.woff2':'font/woff2','.wasm':'application/wasm'})[extname(file)]})}catch{await route.abort()}
 })
 page.on('close',()=>proc.stdin.end())
 await page.goto('http://localhost')
 await page.locator('.tag .on').waitFor()
 await page.evaluate(()=>document.fonts.ready)
 return page
}
let page
const shot=async name=>{await page.waitForTimeout(200);await page.screenshot({path:'results/'+name+'.png'})}
try{
 page=await open()
 await shot('launch')
 await page.locator('.model').click()
 await shot('settings')
 await page.locator('#port').fill('0')
 await page.getByText('Test',{exact:true}).click()
 await page.getByText(/65535/).last().waitFor()
 await shot('error')
 await page.locator('#port').fill('8081')
 await page.getByText('Test',{exact:true}).click()
 await page.locator('.tag .on').waitFor()
 await page.getByText('Done',{exact:true}).click()
 await page.fill('#draft','Draft for chat only')
 await page.locator('.modes button').last().click()
 await page.locator('.code').waitFor()
 assert.equal(await page.inputValue('#draft'),'')
 await shot('code')
 await page.locator('[title="Toggle theme"]').click()
 await page.setViewportSize({width:775,height:580})
 await shot('narrow')
 await page.locator('.modes button').first().click()
 await page.waitForFunction(()=>document.querySelector('#draft').value==='Draft for chat only')
 await shot('dark')
 if(process.argv.includes('--live')){
 await page.setViewportSize({width:1140,height:780})
 await page.fill('#draft','Write the words cobalt, jade, amber and ochre, one per line, in that order. Then give a numbered list of 16 different shades of blue.')
 await page.locator('.submit').click()
 await page.waitForFunction(()=>document.querySelector('.answer')?.textContent.trim().length>0,null,{timeout:90000});console.log('First text',await page.locator('.submit').getAttribute('title'));
 await page.locator('.submit').click()
 await page.getByText('Stopped',{exact:true}).first().waitFor()
 await shot('stopped')
 await page.getByText('Retry last').click()
 await page.locator('article').nth(1).waitFor()
 await page.locator('[title="Send"]').waitFor({timeout:120000})
 assert.match(await page.locator('.answer').last().innerText(),/ochre/i)
 await shot('answer')
 await page.close()
 await new Promise(r=>setTimeout(r,600))
 page=await open()
 await page.fill('#search','cobalt')
 await page.waitForTimeout(500)
 assert.equal(await page.locator('article').count(),2)
 assert.equal(await page.getByText('Stopped',{exact:true}).count(),1)
 assert.match(await page.locator('.answer').last().innerText(),/ochre/i)
 await shot('restart')
 }
 await page.close()
 const repo=resolve(profile,'Prism')
 await mkdir(repo)
 const git=(...args)=>execFileSync('git',args,{cwd:repo,windowsHide:true})
 git('init','-q','-b','main');git('config','core.autocrlf','false')
 const lines=Array.from({length:350},(_,i)=>'export const shade'+i+' = '+i)
 const file=resolve(repo,'palette.js')
 await writeFile(file,lines.join('\n'))
 git('add','--','palette.js')
 git('-c','user.name=Mata','-c','user.email=test@example.invalid','-c','commit.gpgsign=false','commit','-qm','Add palette')
 await writeFile(file,lines.map((s,i)=>i%12?s:s+' + 1').join('\n'))
 for(let i=0;i<45;i++)await writeFile(resolve(repo,'notes-'+i+'.md'),'Example '+i)
 await new Promise(r=>setTimeout(r,450))
 page=await open(repo)
 await page.locator('.git-open').click()
 await page.locator('.git-connect').click()
 await page.locator('.gitlist [title="palette.js"]').click()
 await page.locator('.stage-hunk').first().waitFor()
 assert.equal(await page.locator('.stage-hunk').count(),30)
 for(const theme of ['light','dark']){
 if(theme==='dark')await page.locator('[title="Toggle theme"]').click()
 for(const [width,height] of [[1225,840],[1440,900],[775,620]]){
 await page.setViewportSize({width,height})
 await shot('git-'+theme+'-'+width)
 assert.equal(await page.locator('.overlay').isVisible(),false)
 assert.equal(await page.locator('.gitdetail').isVisible(),true)
 assert.equal(await page.locator('.source').isVisible(),true)
 assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
 }
 }
 await page.locator('[title="Collapse source control"]').click()
 await page.locator('.rail').waitFor({state:'hidden'})
 await shot('git-collapsed')
 console.log('Visual checks passed',profile)
}finally{await browser.close()}
