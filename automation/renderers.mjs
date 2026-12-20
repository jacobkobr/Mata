// Renderer adapters only. Files, approvals, sessions and shell processes stay in Rust.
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
let editor,key,notify
const tabs=new Map()
const clean=s=>s.replace(/^\uFEFF/,'').replaceAll('\r\n','\n')
window.mataEditorBind=fn=>notify=fn
window.mataEditorShow=(path,source,dark,line,saved)=>{
 const parent=document.querySelector('#cm')
 if(!parent)return
 if(editor&&key!==path){tabs.get(key).state=editor.state;editor.destroy();editor=null}
 key=path
 let tab=tabs.get(path)
 if(tab&&saved){tab.base=source;tab.dirty=editor?editor.state.doc.toString()!==clean(source):false;notify(path,tab.dirty,false)}
 if(tab&&tab.base!==source){
   if(tab.dirty){notify(path,true,true)}
   else{tabs.delete(path);editor?.destroy();editor=null;tab=null}
 }
 if(!tab){
   const language=languages[path.split('.').at(-1)]?.()??[]
   tab={base:source,dirty:false}
   tab.state=EditorState.create({doc:clean(source),extensions:[basicSetup,language,EditorView.lineWrapping,palette.of(dark?oneDark:[]),
    EditorView.updateListener.of(update=>{
      if(!update.docChanged)return
      const dirty=update.state.doc.toString()!==clean(tab.base)
      if(tab.dirty!==dirty){tab.dirty=dirty;notify(path,dirty,false)}
    }),
    keymap.of([{key:'Mod-s',run:()=>true}])
   ]})
   tabs.set(key,tab)
 }
 if(!editor)editor=new EditorView({parent,state:tab.state})
 editor.dispatch({effects:palette.reconfigure(dark?oneDark:[])})
 if(line>0){editor.dispatch({selection:{anchor:editor.state.doc.line(Math.min(line,editor.state.doc.lines)).from},scrollIntoView:true})}
 editor.requestMeasure()
 editor.focus()
}
window.mataEditorText=part=>{
 if(!editor)return ''
 const {doc,selection}=editor.state
 if(part==='base')return tabs.get(key).base
 if(part==='selection')return doc.sliceString(selection.main.from,selection.main.to)
 return doc.toString()
}
window.mataEditorTool=action=>{
 if(action==='reset'){editor?.destroy();editor=null;tabs.clear();return}
 if(!editor)return
 if(action==='close'){editor.destroy();editor=null;tabs.delete(key)}
 else if(action==='find')openSearchPanel(editor)
 else if(action==='line')gotoLine(editor)
 else if(action==='theme')editor.dispatch({effects:palette.reconfigure(document.querySelector('.dark')?oneDark:[])})
}
let terminal,observer
window.mataTermOpen=(input,resize)=>{
 const parent=document.querySelector('#pty')
 if(!parent)return
 window.mataTermClose()
 const term=terminal=new Terminal({fontFamily:'Mono, Consolas, monospace',fontSize:13,scrollback:3000,allowProposedApi:false,theme:{background:'#191d1c',foreground:'#e8efea',cursor:'#97dbc1'},cursorBlink:true})
 const fit=new FitAddon()
 term.loadAddon(fit)
 term.open(parent)
 term.onData(data=>input(data))
 term.onResize(({rows,cols})=>resize(rows,cols))
 observer=new ResizeObserver(()=>{if(parent.clientWidth&&parent.clientHeight)fit.fit()})
 observer.observe(parent)
 term.focus()
}
window.mataTermClose=()=>{observer?.disconnect();terminal?.dispose();terminal=null}
window.mataTermWrite=bytes=>terminal?.write(new Uint8Array(bytes))
