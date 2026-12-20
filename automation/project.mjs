import {spawn,execFileSync} from 'node:child_process'
import {resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {createInterface} from 'node:readline'
import {writeFile,mkdtemp,readFile} from 'node:fs/promises'
import {strict as assert} from 'node:assert'
process.chdir(fileURLToPath(new URL('.',import.meta.url)))
const python=process.env.MATA_DEMO==='python'
const profile=process.argv[2]?resolve(process.argv[2]):await mkdtemp(resolve('../target/demo-'))
const dir=resolve(profile,'pigment')
const git=(...args)=>execFileSync('git',args,{cwd:dir,windowsHide:true,encoding:'utf8'})
if(!process.argv[2]){
 const {mkdir}=await import('node:fs/promises')
 await mkdir(dir)
 const files=python?{
 'cli.py':`from pathlib import Path
from config import parse


def main():
    options = parse()
    Path(options.file).write_text(options.color, encoding='utf-8')


if __name__ == '__main__':
    main()
`,
 'config.py':`import argparse


def parse():
    parser = argparse.ArgumentParser(description='Write a color to a file.')
    parser.add_argument('file')
    parser.add_argument('color')
    return parser.parse_args()
`,
 'test_config.py':`import unittest
from unittest.mock import patch
from config import parse


class ParserTests(unittest.TestCase):
    @patch('sys.argv', ['cli.py', 'example', 'blue'])
    def test_color(self):
        self.assertEqual(parse().color, 'blue')

# New CLI integration tests belong in test_cli.py.
`,
 'README.md':'# Pigment\n\nRun python cli.py FILE COLOR to write the selected color to a file.\n\n## Tests\n\nRun python -m unittest to check the CLI.\n',
 'credits.txt':'A\n','notes.txt':'B\n'
 }:{
 'package.json':'{"name":"pigment","type":"commonjs","scripts":{"test":"node --test"}}\n',
 'cli.js':`const fs = require('node:fs')
const { parse } = require('./config')
const opts = parse(process.argv.slice(2))
if (opts.help) {
  console.log('Usage: node cli.js FILE COLOR')
} else {
  fs.writeFileSync(opts.file, opts.color)
}
`,
 'config.js':`exports.parse = args => {
  if (args.includes('--help')) return { help: true }
  if (args.length !== 2) throw Error('Expected FILE and COLOR')
  return { file: args[0], color: args[1] }
}
`,
 'config.test.js':`const test = require('node:test')
const assert = require('node:assert/strict')
const { parse } = require('./config')
test('help', () => assert.equal(parse(['--help']).help, true))
test('normal', () => assert.equal(parse(['sample', 'blue']).file, 'sample'))
// Put new CLI integration tests in a new file named cli.test.js.
`,
 'README.md':'# Pigment\n\nRun node cli.js FILE COLOR to write the selected color to a file.\n\n## Tests\n\nRun node --test to check the CLI.\n',
 'credits.txt':'A\n','notes.txt':'B\n'}
 for(const [name,data] of Object.entries(files))await writeFile(resolve(dir,name),data)
 git('init','-q');git('config','core.autocrlf','false');git('add',...Object.keys(files))
 git('-c','user.name=Mata Fixture','-c','user.email=test@example.invalid','-c','commit.gpgsign=false','commit','-qm','Fixture')
 await writeFile(resolve(dir,'credits.txt'),'local staged\n');git('add','credits.txt')
 await writeFile(resolve(dir,'notes.txt'),'local unstaged\n')
}
console.log(profile)
const exe=resolve('../target/workbench/mata.exe')
const child=spawn(exe,['--visual-harness'],{env:{...process.env,MATA_PROFILE:profile,MATA_PROJECT:dir},windowsHide:true})
child.stderr.pipe(process.stderr)
const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]()
const send=cmd=>child.stdin.write(JSON.stringify(cmd)+'\n')
async function next(){
 let event=await lines.next()
 assert.ok(!event.done)
 const {Ok,Err}=JSON.parse(event.value);assert.ok(Ok,Err);return Ok
}
try{
 let state=await next()
 assert.equal(state.mode,1)
 if(!process.argv[2]){
 send({Edit:[state.thread,'8081','mata-local','Add a --dry-run option that prints the planned changes without writing them. Update the help, tests and documentation.']})
 let step='';do{state=await next();if(step!==state.status){console.log(state.status,state.activity.at(-1));step=state.status}}while(state.busy)
 }
 console.log(state.activity,state.status,state.messages.at(-1))
 console.log(JSON.stringify(state.changes,null,1))
 const {createHash}=await import('node:crypto')
 const digest=createHash('sha256').update(JSON.stringify(state.changes)).digest('hex')
 console.log('Review digest',digest)
 if(process.argv[3]){
   assert.equal(digest,process.argv[3],'inspect all proposed files before running generated code')
   assert.match(profile,/\\target\\demo-[\w-]+$/)
   const request=async cmd=>{send(cmd);state=await next();return state}
   const path=name=>resolve(dir,name)
   const check=async label=>{
    await request({RequestCheck:''})
    assert.ok(state.approval,state.status)
    assert.ok(state.approval[1].includes(label),state.approval[1])
    await request({AnswerCheck:[state.approval[0],true]})
    while(state.checking||state.busy)state=await next()
    console.log(label,state.output,state.activity.slice(-10),JSON.stringify(state.changes))
    assert.match(state.output?.[1]??'',/Passed/)
   }
   assert.ok(state.changes.length>=3)
   assert.ok(state.changes.some(c=>c.kind==='Create'&&(python?c.path==='test_cli.py':c.path.endsWith('.test.js'))))
   const read=name=>readFile(path(name),'utf8')
   const script=python?'cli.py':'cli.js'
   const source=await read(script)
   const original=await read('README.md')
   const docs=state.changes.find(c=>c.path==='README.md')
   let skip=docs.parts.findIndex(p=>p.old&&p.old.replaceAll('\x60','')===p.new.replaceAll('\x60',''))
   if(skip<0&&docs.parts.length>1&&docs.parts[0].new.includes('--dry-run'))skip=docs.parts.length-1
   if(skip>=0&&docs.parts[skip].enabled)await request({Toggle:[docs.path,skip,false]})
   console.log('Skipped optional README hunk',skip)
   await writeFile(path(script),source+'// external\n')
   await request({Decide:[state.thread,true]})
   assert.match(state.status,/Conflict/)
   assert.equal(await read('README.md'),original)
   assert.equal(await read(script),source+'// external\n')
   await writeFile(path(script),source)
   await check('Proposal copy')
   assert.equal(await read(script),source)
   await request({Decide:[state.thread,true]})
   assert.match(state.status,/Applied/)
   if(skip>=0)assert.ok((await read('README.md')).includes(docs.parts[skip].old))
   await check('Working tree')
   const cli=(...args)=>execFileSync(python?'python':process.execPath,[script,...args],{cwd:dir,encoding:'utf8',timeout:5000,windowsHide:true})
   assert.match(cli('--help'),/--dry-run/)
   await writeFile(path('probe.txt'),'unchanged')
   const planned=cli('--dry-run','probe.txt','violet')
   assert.ok(planned.includes('violet')&&planned.includes('probe.txt'),planned)
   assert.equal(await read('probe.txt'),'unchanged')
   cli('probe.txt','violet')
   assert.equal(await read('probe.txt'),'violet')
   assert.equal(git('show',':credits.txt'),'local staged\n')
   console.log('Verified CLI, conflict protection and both test contexts',planned)
 }
 assert.equal(git('diff','--cached','--name-only').trim(),'credits.txt')
 assert.equal(await readFile(resolve(dir,'notes.txt'),'utf8'),'local unstaged\n')
}finally{child.stdin.end()}
