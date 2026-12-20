import {remote} from 'webdriverio'
import {spawn} from 'node:child_process'
import {mkdir,mkdtemp} from 'node:fs/promises'
import {resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import assert from 'node:assert/strict'
import {setTimeout as wait} from 'node:timers/promises'
process.chdir(fileURLToPath(new URL('.',import.meta.url)))
await mkdir('results',{recursive:true})
const profile=await mkdtemp(resolve('../target/desktop-'))
const exe=resolve('../target/'+(process.argv.includes('--release')?'release':'debug')+'/mata.exe')
const driver=spawn('tauri-driver',['--native-driver',resolve('../target/driver/msedgedriver.exe'),'--port','4456','--native-port','9526'],{windowsHide:true,env:{...process.env,MATA_PROFILE:profile,WEBVIEW2_USER_DATA_FOLDER:resolve(profile,'webview')},stdio:'inherit'})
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
} catch(e){
 if(app){await capture('failure').catch(()=>{});console.log((await app.getPageSource().catch(()=>'' )).slice(0,1000))}
 throw e
} finally{
 if(app)await app.deleteSession().catch(()=>{})
 driver.kill()
}
