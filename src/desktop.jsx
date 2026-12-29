import { version } from "../tauri.conf.json";
import React, {useEffect,useState} from 'react'
import {createRoot} from 'react-dom/client'
import {invoke} from '@tauri-apps/api/core'
import {Play,RefreshCw,Download,Trash2,Settings,Link,Plus,Clapperboard,Radio} from 'lucide-react'
import './desktop.css'

function Quality(){
  return <select name="quality" aria-label="Quality MP4">{[360,480,720].map(q=><option key={q} value={q}>{q}p</option>)}</select>
}

function App(){
  const [data,setData]=useState(undefined)
  const [page,setPage]=useState('New videos')
  const [panel,setPanel]=useState('')
  const [error,setError]=useState('')
  async function send(action,input='',quality=360,shorts=false){
    try{
      const result=await invoke('desktop',{action,input,quality:Number(quality),shorts})
      setData(result)
      if(action!=='poll'){
        setError('')
        setPanel('')
        if(action==='link')setPage('New videos')
      }
    }catch(e){setError(String(e))}
  }
  useEffect(()=>{
    const timer=setTimeout(()=>send('poll'),data?.busy?300: data===undefined?0:3000)
    return ()=>clearTimeout(timer)
  },[data])
  function submit(e){
    e.preventDefault()
    const fields=new FormData(e.target)
    send(e.nativeEvent.submitter.value,fields.get('input'),fields.get('quality')||360,fields.has('shorts'))
  }
  if(data===undefined)return <p>{error||'Opening…'}</p>
  const setup=!data
  const videos=page==='New videos'
  const list=setup?[]:videos?data.videos:data.channels
  const form=setup?'Database SQLite':panel
  return <>
    <header><strong><Play fill="currentColor"/>TubeSelect <small>v{version}</small></strong>
    {!setup&&<>
      <button onClick={()=>setPanel('Download from link')}><Link/>Link</button>
      <button disabled={data.busy} onClick={()=>setPanel('Add channel')}><Plus/>Channel</button>
      <button className="primary" disabled={data.busy} onClick={()=>send('refresh')}><RefreshCw/>Refresh</button>
    </>}</header>
    {!setup&&<nav>
      <button className={videos?'selected':''} onClick={()=>setPage('New videos')}><Clapperboard/>New videos <small>{data.videos.length}</small></button>
      <button className={!videos?'selected':''} onClick={()=>setPage('Channels')}><Radio/>Channels <small>{data.channels.length}</small></button>
      <button onClick={()=>setPanel('Settings')}><Settings/>Settings</button>
    </nav>}
    <main>
      {form&&<form key={form} onSubmit={submit}>
        <h2>{form}</h2>
        {setup?<><input name="input" placeholder="~/Documents/youtube.sqlite3" required autoFocus/>
          <button value="open">Open existing</button><button className="primary" value="create">Create new</button></>:
        panel==='Settings'?<>
          <p>Database · {data.database}</p>
          <label>Download folder<input name="input" defaultValue={data.directory} placeholder="Default Downloads folder"/></label>
          <button value="directory">Save</button>
        </>:<>
          <input required autoFocus name="input" placeholder={panel==='Add channel'?'ID UC… or link /channel/…':'Link YouTube'}/>
          {panel==='Add channel'?<><label><input type="checkbox" name="shorts"/>Include Shorts</label><button value="add" disabled={data.busy}>Add</button></>:<><Quality/><button value="link">Download MP4</button></>}
        </>}
        {!setup&&<button type="button" onClick={()=>setPanel('')}>Close</button>}
      </form>}
      {!setup&&list.length===0&&<p>{videos?'No pending videos':'Add a channel to get started'}</p>}
      {list.map(item=>{
        const position=data.positions[item.id]
        return <article key={item.id}>
          <div><b>{item.title||item.name}</b><small>{videos?item.channel:item.shorts?'Shorts included':'Shorts excluded'}</small>
          {videos&&data.errors[item.id]&&<p role="alert">{data.errors[item.id]}</p>}</div>
          {videos&&(position===undefined?<form onSubmit={submit}><input type="hidden" name="input" value={item.id}/><Quality/><button value="download"><Download/>MP4</button></form>:<small>{position?'Queued · '+position:'Download…'}</small>)}
          <button disabled={position!==undefined} aria-label={videos?'Discard video':'Remove channel'} onClick={()=>{
            if(confirm(videos?'Permanently discard this video?':'Remove this channel?'))send(videos?'discard':'remove',item.id)
          }}><Trash2/></button>
        </article>
      })}
    </main>
    <footer role="status">{error||data?.status||data?.directory}</footer>
  </>
}
createRoot(document.getElementById('root')).render(<App/>)
