// Loopback protocol fixture, never a substitute for two live models.
import {createServer} from 'node:http'
import assert from 'node:assert/strict'
import {writeFile} from 'node:fs/promises'
import {resolve} from 'node:path'
export async function compare(open,profile){
 const requests=[]
 const server=createServer(async(req,res)=>{
 if(req.url==='/v1/models'){
 res.end(JSON.stringify({data:[{id:'Fixture-A',aliases:['second-name']},{id:'Fixture-B'}]}));return
 }
 let text=''
 for await(const chunk of req)text+=chunk
 const body=JSON.parse(text)
 requests.push(body)
 const n=requests.length
 res.writeHead(200,{'Content-Type':'text/event-stream'})
 const part=content=>res.write('data: '+JSON.stringify({choices:[{delta:{content}}]})+'\n\n')
 if(n===5){
    part('## Response\n\n'+'Read the source before applying an edit.\n\n'.repeat(42))
    await new Promise(r=>setTimeout(r,1250))
    part('\n\n~~~rust\nfn main() {}\n~~~\n\n|Name|Meaning|\n|---|---|\n|X|Example|\n\nDone.')
    res.end('data: [DONE]\n\n')
    return
 }
 part(n===1?'partial A':n===2?'chosen B':n===3?'unused A':'continued')
 if(n===1)return
 if(n===2)await new Promise(r=>setTimeout(r,950))
 res.end('data: [DONE]\n\n')
 })
 await new Promise(r=>server.listen(0,'127.0.0.1',r))
 let page
 try{
 page=await open()
 await page.setViewportSize({width:1225,height:840})
 await page.keyboard.press('Control+n')
 await page.locator('article').waitFor({state:'detached',strict:false}).catch(async()=>{await page.waitForFunction(()=>!document.querySelector('article'))})
 await page.locator('.model').click()
 await page.fill('#port',String(server.address().port))
 await page.getByText('Test',{exact:true}).click()
 await page.locator('.provider-model').nth(1).waitFor()
 assert.equal(await page.locator('.provider-model').count(),2)
 await page.getByText('Done',{exact:true}).click()
 await page.locator('[title="Generation settings"]').click()
 await page.fill('#system','')
 await page.fill('#context','')
 await page.getByText('Save settings',{exact:true}).click()
 await page.fill('#draft','Which answer should I keep?')
 await page.locator('.compare-toggle').click()
 await page.locator('.pick-list input').first().check()
 await page.locator('.pick-list input').last().check()
 await page.locator('.submit').click()
 const a=page.locator('.candidate').first()
 const b=page.locator('.candidate').last()
 await a.getByText('partial A',{exact:true}).waitFor()
 await a.locator('.variant-retry').click()
 await b.getByText('chosen B',{exact:true}).waitFor()
 await a.getByText(/Stopped/).waitFor()
 await page.screenshot({path:'results/comparison-fixture.png'})
 await a.locator('.variant-retry').click()
 await a.getByText('unused A',{exact:true}).waitFor()
 await b.locator('.variant-choose').click()
 await page.locator('.candidate.selected').waitFor()
 await page.close()
 await new Promise(r=>setTimeout(r,600))
 page=await open()
 await page.locator('.candidate.selected').getByText('chosen B',{exact:true}).waitFor()
 await page.fill('#draft','Follow up')
 await page.locator('.submit').click()
 await page.getByText('continued',{exact:true}).waitFor()
 assert.deepEqual(requests.map(r=>r.model),['Fixture-A','Fixture-B','Fixture-A','Fixture-A'])
 assert.deepEqual(requests[0].messages,requests[1].messages)
 assert.deepEqual(requests[0].messages,requests[2].messages)
 assert.deepEqual(requests[3].messages.map(m=>m.content),['Which answer should I keep?','chosen B','Follow up'])
 await writeFile(resolve(profile,'comparison-requests.json'),JSON.stringify(requests,null,2))
 await page.fill('#draft','Describe the source')
 await page.locator('.submit').click()
 await page.locator('article').last().locator('.answer h2').waitFor()
 await page.locator('#scroll').evaluate(el=>el.scrollTop=20)
 await page.locator('.to-end').waitFor()
 await page.locator('.block-copy').waitFor()
 await page.locator('[title="Send"]').waitFor()
 assert.ok(await page.locator('#scroll').evaluate(el=>el.scrollTop<60))
 await page.fill('#draft','Editing and reading')
 await page.locator('#draft').evaluate(el=>el.setSelectionRange(3,7))
 await page.locator('.modes button').last().click()
 await page.locator('.app.code').waitFor()
 await page.locator('.modes button').first().click()
 await page.locator('.app.code').waitFor({state:'detached'})
 await page.waitForFunction(()=>document.querySelector('#draft').value==='Editing and reading')
 await page.locator('.to-end').waitFor()
 assert.equal(await page.inputValue('#draft'),'Editing and reading')
 assert.ok(await page.locator('#scroll').evaluate(el=>el.scrollTop<60))
 assert.deepEqual(await page.locator('#draft').evaluate(el=>[el.selectionStart,el.selectionEnd]),[3,7])
 await page.locator('.to-end').click()
 await page.locator('.to-end').waitFor({state:'hidden'})
 await page.context().grantPermissions(['clipboard-read','clipboard-write'])
 await page.locator('.block-copy').click()
 await page.getByText('✓ Copied',{exact:true}).waitFor()
 assert.equal((await page.evaluate(()=>navigator.clipboard.readText())).trim(),'fn main() {}')
 assert.equal(await page.locator('.answer table').last().isVisible(),true)
 await page.screenshot({path:'results/reading.png'})
 server.close()
 await page.locator('.model').click()
 await page.getByText('Test',{exact:true}).click()
 await page.getByText(/Start a local OpenAI-compatible/).first().waitFor()
 await page.screenshot({path:'results/offline-fixture.png'})
 console.log('Comparison fixture passed, prefix inspected after restart')
 }finally{server.closeAllConnections();server.close();if(page&&!page.isClosed())await page.close()}
}
