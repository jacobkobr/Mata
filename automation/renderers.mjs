// Renderer adapters only. Files, approvals, sessions and shell processes stay in Rust.
import {undo,redo,selectAll,undoDepth,redoDepth} from '@codemirror/commands'
import {basicSetup} from 'codemirror'
import {EditorView,keymap} from '@codemirror/view'
import {EditorState,Compartment} from '@codemirror/state'
import {oneDark} from '@codemirror/theme-one-dark'
import {openSearchPanel,gotoLine} from '@codemirror/search'
import {rust} from '@codemirror/lang-rust'
import {javascript} from '@codemirror/lang-javascript'
import {python} from '@codemirror/lang-python'
import {markdown} from '@codemirror/lang-markdown'
import {json} from '@codemirror/lang-json'
import {html} from '@codemirror/lang-html'
import {css} from '@codemirror/lang-css'
import {Terminal} from '@xterm/xterm'
import {FitAddon} from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'

const languages={rs:rust,py:python,js:javascript,mjs:javascript,cjs:javascript,jsx:()=>javascript({jsx:true}),ts:()=>javascript({typescript:true}),tsx:()=>javascript({jsx:true,typescript:true}),md:markdown,css,html,json}
const palette=new Compartment()
let notify
const tabs=new Map()
const clean=s=>s.replace(/^\uFEFF/,'').replaceAll('\r\n','\n')
const visible=host=>[...tabs.values()].find(t=>t.host===host)
function detach(tab){
 if(!tab?.view)return
 tab.state=tab.view.state
 tab.scroll=tab.view.scrollDOM.scrollTop
 tab.view.destroy()
 tab.view=null
 tab.host=null
}
window.mataEditorBind=fn=>notify=fn
window.mataEditorShow=(path,source,dark,line,host)=>{
 const parent=document.getElementById(host)
 if(!parent)return
 let tab=tabs.get(path)
 const prior=visible(host)
 if(prior!==tab)detach(prior)
 if(!path)return
 if(tab&&tab.host!==host)detach(tab)
 if(tab&&tab.base!==source){
   if(tab.dirty){notify(path,true,true)}
   else{detach(tab);tabs.delete(path);tab=null}
 }
 if(!tab){
   const language=languages[path.split('.').at(-1)]?.()??[]
   tab={base:source,dirty:false,name:path}
   tab.state=EditorState.create({doc:clean(source),extensions:[basicSetup,language,EditorView.lineWrapping,palette.of(dark?oneDark:[]),
    EditorView.updateListener.of(update=>{
      if(!update.docChanged)return
      const dirty=update.state.doc.toString()!==clean(tab.base)
      if(tab.dirty!==dirty){tab.dirty=dirty;notify(tab.name,dirty,false)}
    }),
    keymap.of([{key:'Mod-s',run:()=>true}])
   ]})
   tabs.set(path,tab)
 }
 if(!tab.view){
   tab.host=host
   tab.view=new EditorView({parent,state:tab.state})
   if(tab.scroll)tab.view.scrollDOM.scrollTop=tab.scroll
 }
 const editor=tab.view
 editor.dispatch({effects:palette.reconfigure(dark?oneDark:[])})
 if(line>0)editor.dispatch({selection:{anchor:editor.state.doc.line(Math.min(line,editor.state.doc.lines)).from},scrollIntoView:true})
 editor.requestMeasure()
 if(host==='cm')editor.focus()
}
window.mataEditorText=(part,path)=>{
 const tab=path?tabs.get(path):visible('cm')
 if(!tab)return ''
 const {doc,selection}=tab.view?.state??tab.state
 if(part==='base')return tab.base
 if(part==='selection')return doc.sliceString(selection.main.from,selection.main.to)
 return doc.toString()
}
window.mataEditorAck=(path,disk,reload)=>{
 const tab=tabs.get(path)
 if(!tab)return
 tab.base=disk
 const state=tab.view?.state??tab.state
 if(reload){
   const tx=state.update({changes:{from:0,to:state.doc.length,insert:clean(disk)}})
   if(tab.view)tab.view.dispatch(tx)
   else tab.state=tx.state
 }
 tab.dirty=window.mataEditorText('draft',path)!==clean(disk)
 notify(path,tab.dirty,false)
}
window.mataEditorTool=action=>{
 if(action==='reset'){tabs.forEach(detach);tabs.clear();return}
 if(action==='theme'){
   for(const t of tabs.values())t.view?.dispatch({effects:palette.reconfigure(document.querySelector('.dark')?oneDark:[])})
   return
 }
 const tab=action==='find'||action==='line'?[...tabs.values()].find(t=>t.view?.hasFocus)??visible('cm'):visible('cm')
 if(!tab)return
 if(action==='close'){detach(tab);tabs.delete(tab.name)}
 else if(action==='find')openSearchPanel(tab.view)
 else if(action==='line')gotoLine(tab.view)
}
window.mataEditorMove=(source,to)=>{
 for(const [path,tab] of [...tabs]){
   if(path!==source&&!path.startsWith(source+'/'))continue
   detach(tab)
   tabs.delete(path)
   if(to){tab.name=to+path.slice(source.length);tabs.set(tab.name,tab)}
 }
}
const consoles=new Map()
let onInput,onSize,onFocus
window.mataTermBind=(input,resize,focus)=>{onInput=input;onSize=resize;onFocus=focus}
window.mataTermOpen=id=>{
 const parent=document.createElement('div')
 parent.className='shell-pane'
 parent.dataset.shell=String(id)
 document.querySelector('#pty').appendChild(parent)
 const term=new Terminal({fontFamily:'Mono, Consolas, monospace',fontSize:13,scrollback:3000,allowProposedApi:false,theme:{background:'#181818',foreground:'#ececec',cursor:'#ddd'},cursorBlink:true})
 const fit=new FitAddon()
 term.loadAddon(fit)
 term.open(parent)
 term.onData(data=>onInput(id,data))
 term.onResize(({rows,cols})=>onSize(id,rows,cols))
 parent.addEventListener('focusin',()=>onFocus(id))
 parent.addEventListener('paste',ev=>{
   const text=ev.clipboardData?.getData('text')||''
   if(/[\r\n]/.test(text)&&!confirm('Paste multiple lines into the shell? This may execute commands immediately.')){
     ev.preventDefault();ev.stopImmediatePropagation()
   }
 },true)
 term.attachCustomKeyEventHandler(e=>{
   if(e.type==='keydown'&&e.ctrlKey&&e.key.toLowerCase()==='c'&&term.hasSelection()){
     navigator.clipboard.writeText(term.getSelection()).catch(()=>{})
     e.preventDefault();return false
   }
   if(e.ctrlKey&&e.shiftKey&&e.key.toLowerCase()==='v')return false
   return true
 })
 // The bundled font can replace the initial fallback after the first fit.
 // That changes xterm's cell metrics even when the enclosing pane hasn't moved.
 let frame=0
 const observer=new ResizeObserver(()=>{
   if(frame)return
   frame=requestAnimationFrame(()=>{
     frame=0
     if(parent.isConnected&&parent.clientWidth&&parent.clientHeight)fit.fit()
   })
 })
 observer.observe(parent)
 const screen=parent.querySelector('.xterm-screen')
 if(screen)observer.observe(screen)
 consoles.set(id,{term,parent,observer})
}
window.mataTermLayout=(id,other,focus)=>{
 for(const [n,{parent,term}] of consoles){
   parent.hidden=n!==id&&n!==other
   parent.classList.toggle('current',n===id)
   if(focus&&n===id)requestAnimationFrame(()=>{if(parent.isConnected&&!parent.hidden)term.focus()})
 }
}
window.mataTermClose=id=>{
 const entry=consoles.get(id)
 if(!entry)return
 entry.observer.disconnect();entry.term.dispose();entry.parent.remove();consoles.delete(id)
}
window.mataTermClear=id=>consoles.get(id)?.term.clear()
window.mataTermWrite=(id,bytes)=>consoles.get(id)?.term.write(new Uint8Array(bytes))

// Menu clicks leave the selection in the originating field. Only read the
// clipboard on an explicit Paste, and never send clipboard input to a shell.
function editTarget(){
 const el=document.activeElement
 const view=[...tabs.values()].find(t=>t.view?.hasFocus)?.view
 const field=el.matches('textarea:not(.xterm-helper-textarea),input:is([type=text],[type=search],:not([type]))')&&!el.readOnly
 return {el,view,field}
}
window.mataEdit=async action=>{
 const {el,view,field}=editTarget()
 if(action==='paste'){
   if(!view&&!field)return
   const text=await navigator.clipboard.readText()
   if(!text||document.activeElement!==el)return
   if(view)view.dispatch(view.state.replaceSelection(clean(text)),{scrollIntoView:true,userEvent:'input.paste'})
   else if(!document.execCommand('insertText',false,text))throw Error('Paste unavailable')
 }else if(view){
   if(action==='copy'||action==='cut'){
     const state=view.state
     const text=state.selection.ranges.map(r=>state.sliceDoc(r.from,r.to)).join('\n')
     await navigator.clipboard.writeText(text)
     if(action==='cut'&&view.state===state&&view.hasFocus)
       view.dispatch(state.replaceSelection(''),{scrollIntoView:true,userEvent:'delete.cut'})
   }else ({undo,redo,selectAll})[action](view)
 }else if((field||action==='copy')&&!document.execCommand(action))throw Error('Command unavailable')
}

function updateEditItems(panel){
 const {el,view,field}=editTarget()
 const selected=view?!view.state.selection.main.empty:field?el.selectionStart!==el.selectionEnd:!window.getSelection()?.isCollapsed
 const enabled={
   undo:view?undoDepth(view.state):field&&document.queryCommandEnabled('undo'),
   redo:view?redoDepth(view.state):field&&document.queryCommandEnabled('redo'),
   selectAll:field||view,cut:selected&&(view||field),copy:selected,paste:field||view
 }
 for(const item of panel.querySelectorAll('[data-edit]'))item.disabled=!enabled[item.dataset.edit]
}

// DOM focus, hover and arrow navigation stay in the renderer. The application
// commands and their availability are owned by the Rust views.
let trigger,origin
const menuItems=()=>[...trigger.nextElementSibling.querySelectorAll('button:enabled')].filter(b=>b.getClientRects().length)
function dismissMenu(){
 if(!trigger)return
 trigger.setAttribute('aria-expanded','false')
 trigger=null
 if(document.activeElement.closest('.menu-group'))origin?.focus({preventScroll:true})
 origin=null
}
function showMenu(button){
 dismissMenu()
 origin=document.activeElement
 trigger=button
 const panel=button.nextElementSibling
 if(panel.querySelector('[data-edit]'))updateEditItems(panel)
 button.setAttribute('aria-expanded','true')
 panel.scrollTop=0
}
document.addEventListener('mousedown',e=>{
 if(e.target.closest('.menu-group'))e.preventDefault()
})
document.addEventListener('pointerdown',e=>{
 if(trigger&&!e.target.closest('.menu-group'))dismissMenu()
})
document.addEventListener('pointerover',e=>{
 const button=e.target.closest('.menu-trigger')
 if(trigger&&button&&button!==trigger&&button.closest('.app-menus')&&trigger.closest('.app-menus'))showMenu(button)
})
document.addEventListener('click',e=>{
 const button=e.target.closest('.menu-trigger')
 if(button&&button!==trigger){
   showMenu(button)
   if(e.detail===0)menuItems()[0]?.focus()
 }else if(button||e.target.closest('.menu-panel button'))dismissMenu()
},true)
window.addEventListener('blur',dismissMenu)
window.addEventListener('keydown',e=>{
 const focused=document.activeElement
 const key=e.key
 if(!trigger){
   if(key==='F10'&&!e.shiftKey&&document.querySelector('.app-menus')&&!document.querySelector('.overlay:not([hidden]),.context')){
     showMenu(document.querySelector('.app-menus .menu-trigger'))
   }else if(focused.matches('.menu-trigger')&&['ArrowDown','ArrowUp'].includes(key)){
     showMenu(focused)
   }else return
 }
 const shortcut=menuItems().find(b=>b.dataset.key===key.toLowerCase())
 if(shortcut&&!e.ctrlKey&&!e.altKey&&!e.metaKey)shortcut.click()
 else if(['ArrowLeft','ArrowRight'].includes(key)&&trigger.closest('.app-menus')){
   const buttons=[...document.querySelectorAll('.app-menus .menu-trigger')]
   showMenu(buttons[(buttons.indexOf(trigger)+(key==='ArrowLeft'?-1:1)+buttons.length)%buttons.length])
   menuItems()[0]?.focus()
 }else if(['ArrowDown','ArrowUp','Home','End','F10'].includes(key)){
   const items=menuItems(),i=items.indexOf(focused)
   const next=key==='End'||(key==='ArrowUp'&&i<0)?items.length-1:
     key==='ArrowDown'?i+1:key==='ArrowUp'?i-1:0
   items.at(next%items.length)?.focus()
 }else if(key==='Escape')dismissMenu()
 else if(key==='Enter'||key===' '){
   if(focused.closest('.menu-panel'))focused.click()
   else menuItems()[0]?.focus()
 }else{
   if(!['Control','Shift','Alt','Meta'].includes(key))dismissMenu()
   return
 }
 e.preventDefault()
 e.stopPropagation()
},true)

// Persist only panel dimensions. The OS and native layer own the window.
const limits={sidebar:[185,450,240],dock:[300,760,380],bottom:[130,900,250],split:[15,85,50]}
for(const [name,[min,max,def]] of Object.entries(limits)){
 const size=Number(localStorage.getItem('pane.'+name))||def
 document.documentElement.style.setProperty('--'+name,Math.max(min,Math.min(size,max))+(name==='split'?'%':'px'))
}
document.addEventListener('pointerdown',e=>{
 const name=e.target.dataset.divider
 if(!Object.hasOwn(limits,name))return
 const [min,max,def]=limits[name],d=e.target
 e.preventDefault();d.setPointerCapture(e.pointerId)
 const apply=value=>{
   const n=Math.max(min,Math.min(value,max))
   document.documentElement.style.setProperty('--'+name,n+(name==='split'?'%':'px'))
   localStorage.setItem('pane.'+name,n)
 }
 d.onpointermove=ev=>{
   const box=d.parentNode.getBoundingClientRect()
   if(name==='split')apply(box.width?100*(ev.clientX-box.left)/box.width:50)
   else apply(name==='sidebar'?ev.clientX:name==='dock'?innerWidth-ev.clientX:innerHeight-ev.clientY)
 }
 d.onlostpointercapture=()=>d.onpointermove=null
 d.ondblclick=()=>apply(def)
})
