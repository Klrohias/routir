import type { Row } from '../types/workspace'

export type Picture={url:string;name:string}
export type Answer={model:string;text:string;images:Picture[];error:string;tokens?:number;seconds?:string}
export type Turn={prompt:string;images:Picture[];answers:Answer[];chosen:number;markdown:boolean}
export const endpoints={embeddings:'embeddings',rerank:'rerank',responses:'responses',chat:'chat/completions',generate:'images/generations',edit:'images/edits',messages:'messages',gemini:'gemini'}
export type Mode=keyof typeof endpoints
export function userContent(prompt:string,images:Picture[],chat:boolean){
  if(!images.length)return prompt
  return [
    {type:chat?'text':'input_text',text:prompt},
    ...images.map(({url})=>chat?{type:'image_url',image_url:{url}}:{type:'input_image',image_url:url})
  ]
}
export function readPicture(file:File):Promise<Picture>{
  return new Promise((resolve,reject)=>{
    const reader=new FileReader()
    reader.onload=()=>resolve({name:file.name,url:String(reader.result)})
    reader.onerror=()=>reject(new Error('无法读取图片'))
    reader.readAsDataURL(file)
  })
}
function collect(data:Row,answer:Answer){
  if(data.usage)answer.tokens=data.usage.total_tokens ?? (data.usage.input_tokens || 0)+(data.usage.output_tokens || 0)
  if(!answer.text)answer.text=data.choices?.[0]?.message?.content || data.output_text || data.output?.flatMap((item:Row)=>item.content || []).map((part:Row)=>part.text || part.refusal).join('') || ''
  const format=['jpeg','webp'].includes(data.output_format)?data.output_format:'png'
  for(const item of [...(data.data || []),...(data.output || [])]){
    const encoded=item.b64_json || (item.type==='image_generation_call' && item.result)
    const url=encoded?'data:image/'+format+';base64,'+encoded:item.url
    if(typeof url==='string' && /^(https?:\/\/|data:image\/(png|webp|jpeg);base64,)/i.test(url)){
      answer.images.push({name:'output-'+(answer.images.length+1)+'.'+format,url})
    }
  }
}
export async function receive(response:Response,answer:Answer,raw:boolean,scroll:()=>void){
  if(!response.ok){
    const data=await response.json().catch(()=>null)
    throw new Error(data?.error?.message || (response.status===413?'请求超过 32 MiB，请减少图片或清空上文':'请求失败 · HTTP '+response.status))
  }
  if(!response.headers.get('content-type')?.includes('text/event-stream')){
    const data=await response.json()
    if(raw)answer.text=JSON.stringify(data,null,2)
    else collect(data,answer)
    return
  }
  const reader=response.body!.pipeThrough(new TextDecoderStream()).getReader()
  let pending=''
  let complete=false
  try{
    while(true){
      const {done,value}=await reader.read()
      pending+=done?'\n':value
      const lines=pending.split('\n')
      pending=lines.pop()!
      for(const line of lines){
        if(!line.startsWith('data:'))continue
        const text=line.slice(5).trim()
        if(text==='[DONE]'){complete=true;continue}
        if(!text)continue
        const event=JSON.parse(text)
        if(event.error || ['error','response.failed','response.incomplete'].includes(event.type))throw new Error(event.error?.message || event.response?.error?.message || event.message || '响应未完成')
        if(event.type==='response.completed'){complete=true;collect(event.response,answer)}
        if(event.usage)answer.tokens=event.usage.total_tokens
        const choice=event.choices?.[0]
        if(choice?.finish_reason)complete=true
        answer.text+=choice?.delta?.content || (event.type==='response.output_text.delta'?event.delta:'')
      }
      scroll()
      if(done)break
    }
    if(!complete)throw new Error('响应流提前结束')
  }finally{await reader.cancel().catch(()=>{})}
}
