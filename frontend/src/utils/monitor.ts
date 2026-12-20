import type { Row } from '../types/workspace'
export const presets:Row={
  messages:{messages:[{role:'user',content:'Reply OK'}],max_tokens:32},
  gemini:{contents:[{role:'user',parts:[{text:'Reply OK'}]}],generationConfig:{maxOutputTokens:32}},
  'chat/completions':{messages:[{role:'user',content:'Reply OK'}],stream:true,stream_options:{include_usage:true},max_completion_tokens:32},
  responses:{input:'Reply OK',stream:true,max_output_tokens:32},
  'responses.ws':{input:'Reply OK',max_output_tokens:32},
  embeddings:{input:'test'},rerank:{query:'test',documents:['test','example'],top_n:1},
  'images/generations':{prompt:'A red dot',n:1},
  'images/edits':{prompt:'Add a red dot',images:[{image_url:''}],n:1}
}
export function probeProtocols(upstream:Row|undefined,model:string):string[]{
  const overrides=upstream?.model_protocols
  return protocols({protocols:overrides && Object.hasOwn(overrides,model)?overrides[model]:upstream?.protocols||[]})
}
export function protocols(model:Row){
  const modes:string[]=model.protocols
  return modes.includes('responses')?[...modes,'responses.ws']:modes
}

export function summarize(rows:Row[]){
  const total=(field:string)=>rows.reduce((v,r)=>v+Number(r[field]||0),0)
  const n=total('n'),ok=total('ok'),rate=n?ok/n:null
  const state=rate==null?'unknown':rate>=0.99?'healthy':rate>=0.9?'degraded':'failed'
  return {n,ok,rate,state,probes:total('probes'),last:rows[0]?.last_at,
    status:{unknown:'暂无数据',healthy:'正常',degraded:'波动',failed:'异常'}[state],
    percent:rate==null?'—':(100*rate).toFixed(2)+'%',
    latency:ok?Math.round(total('duration')/ok):null,
    first:total('streamed')?Math.round(total('first_total')/total('streamed')):null,
    speed:total('token_ms')?Number((total('tokens')*1000/total('token_ms')).toFixed(1)):null}
}
export const ms=(n:number|null)=>n==null?'—':n+' ms'
