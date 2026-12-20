import {remote} from 'webdriverio'
import {spawn,execFileSync} from 'node:child_process'
import {mkdir,mkdtemp,writeFile,readFile} from 'node:fs/promises'
import {resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import assert from 'node:assert/strict'
import {setTimeout as wait} from 'node:timers/promises'
process.chdir(fileURLToPath(new URL('.',import.meta.url)))
await mkdir('results',{recursive:true})
const profile=await mkdtemp(resolve('../target/desktop-'))
const exe=resolve('../target/'+(process.argv.includes('--release')?'release':'workbench')+'/mata.exe')
const coding=process.argv.includes('--code')
const root=resolve(profile,'pigment')
const line='pub fn double(n: i32) -> i32 { n + 2 }'
const fixed='pub fn double(n: i32) -> i32 { n * 2 }'
const tail='\n\n#[test]\nfn doubles_three() {\n    std::thread::sleep(std::time::Duration::from_millis(900));\n    assert_eq!(double(3), 6);\n}\n'
const source=resolve(root,'src/lib.rs')
if(coding){
 await mkdir(resolve(root,'src'),{recursive:true})
 await writeFile(resolve(root,'Cargo.toml'),'[package]\nname="pigment"\nversion="0.1.0"\nedition="2024"\n[workspace]\n')
 await writeFile(source,line+tail)
 const run=(cmd,...args)=>execFileSync(cmd,args,{cwd:root,windowsHide:true})
 run('cargo','generate-lockfile','--offline')
 run('git','init','-q')
 await writeFile(resolve(root,'notes.txt'),'initial')
 run('git','add','Cargo.toml','Cargo.lock','notes.txt','src/lib.rs')
 run('git','-c','user.name=Mata Fixture','-c','user.email=test@example.invalid','-c','commit.gpgsign=false','commit','-qm','Fixture')
 await writeFile(resolve(root,'notes.txt'),'dirty')
 await writeFile(resolve(root,'untracked.txt'),'untouched')
}
const driver=spawn('tauri-driver',['--native-driver',resolve('../target/driver/msedgedriver.exe'),'--port','4456','--native-port','9526'],{windowsHide:true,env:{...process.env,MATA_PROFILE:profile,...(coding?{MATA_PROJECT:root}:{}),WEBVIEW2_USER_DATA_FOLDER:resolve(profile,'webview')},stdio:'inherit'})
let app
async function capture(name){
 await wait(250)
 await app.saveScreenshot('results/desktop-'+name+'.png')
}
async function open(){
 app=await remote({hostname:'127.0.0.1',port:4456,logLevel:'error',connectionRetryCount:0,connectionRetryTimeout:30000,capabilities:{'tauri:options':{application:exe}}})
 await wait(1800)
 if(!await app.$('.tag .on').isExisting()){
 console.log(await app.execute(()=>[location.href,typeof window.mataConnect,typeof window.wasmBindings,typeof window.__TAURI__,performance.getEntriesByType('resource').map(e=>[e.name,e.transferSize])]))
 console.log(await app.getLogs('browser').catch(()=>[]))
 }
 await app.$('.tag .on').waitForExist({timeout:6000})
}
try{
 await wait(1200)
 await open()
 if(coding){
 const click=async selector=>app.$(selector).click()
 const waitFor=async selector=>app.$(selector).waitForDisplayed({timeout:15000})
 const approve=async(ok,expected)=>{
 await click('.run')
 await app.$('#filter').setValue('doubles_three')
 await click('footer .primary')
 await waitFor('.overlay pre')
 assert.match(await app.$('.overlay pre').getText(),/cargo test --locked --offline --lib doubles_three/)
 await capture('approval')
 await click(ok?'footer .primary':'footer button:first-child')
 if(!ok){await waitFor('.notice');await capture('denied');assert.match(await app.$('.notice').getText(),/declined/);return}
 await waitFor('.output')
 await click('.modes button:first-child')
 await app.$('.code').waitForExist({reverse:true})
 await click('.modes button:last-child')
 await app.waitUntil(async()=> (await app.$('.output .filebar span:not(.icon)').getText()).includes(expected),{timeout:65000})
 await capture(expected.toLowerCase())
 }
 await waitFor('.projectbar')
 await click('[title="src/lib.rs"]')
 await waitFor('.editor pre')
 await capture('workspace')
 await click('[title="Include file in task"]')
 await waitFor('.chip summary')
 assert.equal(await app.$('#draft').getValue(),'')
 await click('.chip summary')
 assert.match(await app.$('.chip pre').getText(),/doubles_three/)
 await capture('attachment')
 await click('[title="Remove attachment"]')
 await app.$('.chip').waitForExist({reverse:true})
 await click('[title="Close file"]')
 await click('[title="Search project text"]')
 await app.$('#grep').setValue('doubles_three')
 await app.keys('Enter')
 await waitFor('.hit')
 await click('.hit')
 await waitFor('.matched')
 assert.match(await app.$('.matched').getText(),/doubles_three/)
 await capture('search-project')
 await click('.rail .tabs button:nth-child(2)')
 await approve(false)
 await approve(true,'Failed')
 await click('[title="Close output"]')
 await click('.intent button:last-child')
 await app.$('#draft').setValue('Replace line 1 with exactly this Rust code to fix doubles_three: '+fixed)
 await click('.submit')
 await waitFor('footer .primary')
 await click('footer .primary')
 await app.$('.diff').waitForDisplayed({timeout:90000})
 const review=await app.$('.diff').getText()
 assert.ok(review.includes(fixed),review)
 await capture('review')
 assert.equal(await readFile(source,'utf8'),line+tail)
 await click('footer .primary')
 await app.waitUntil(async()=> (await readFile(source,'utf8'))===fixed+tail)
 await approve(true,'Passed')
 assert.equal(await readFile(resolve(root,'notes.txt'),'utf8'),'dirty')
 assert.equal(await readFile(resolve(root,'untracked.txt'),'utf8'),'untouched')
 console.log('Code checks passed',profile)
 } else {
 await capture('launch')
 assert.equal(await app.$('.tasktools').isDisplayed(),false)
 await app.$('.model').click()
 await capture('settings')
 await app.$('.close').click()
 await app.$('.modes button:last-child').click()
 await app.$('.code').waitForExist()
 await capture('code')
 await app.$('.modes button:first-child').click()
 await app.$('.code').waitForExist({reverse:true})
 if(process.argv.includes('--live')){
 await app.$('#draft').setValue('Give a numbered list of 30 English words for different shades of blue. Start with cerulean and azure.')
 await app.$('.submit').click()
 await app.waitUntil(async()=>await app.$('.answer').isExisting()&&(await app.$('.answer').getText()).length>0,{timeout:90000,interval:60})
 await app.$('[title="Stop"]').click()
 await app.waitUntil(async()=> (await app.$('.byline').getText()).includes('Stopped'))
 await capture('stopped')
 await app.$('.foot button').click()
 await app.waitUntil(async()=> (await app.$$('article')).length===2,{timeout:15000})
 await app.$('[title="Send"]').waitForExist({timeout:150000})
 await capture('answer')
 await app.deleteSession();app=null;await wait(1250)
 await open()
 await app.$('#search').setValue('cerulean')
 await wait(400)
 assert.equal((await app.$$('article')).length,2)
 assert.match(await app.$('.byline').getText(),/Stopped/)
 assert.match(await app.$('article:last-child .answer').getText(),/azure/i)
 await capture('restart')
 }
 console.log('Native desktop checks passed',profile)
 }
} catch(e){
 if(app){await capture('failure').catch(()=>{});console.log(await app.execute(()=>document.body.innerText.slice(-650)))}
 throw e
} finally{
 if(app)await app.deleteSession().catch(()=>{})
 driver.kill()
}
