const __vite__mapDeps=(i,m=__vite__mapDeps,d=(m.f||(m.f=["assets/src-CgJ_S7iN.js","assets/index-wko1SxMf.js","assets/chunk-DECur_0Z.js","assets/preload-helper-Dd-HcVz_.js","assets/dialog-CR7v3sFY.js","assets/floating-ui.dom-DfzhMCdC.js","assets/layout-CVliI1VQ.js","assets/direction-COgEaP7e.js","assets/iconify-B6tF9hvV.js","assets/render-4UWmIA0J.js","assets/color-C7ug9IUS.js","assets/constants-CGQhq4Cr.js","assets/vue.runtime.esm-bundler-xbvXCzoe.js","assets/dist-Bea1ntGp.js","assets/src-C4Fp122X.js","assets/export-Cozdczp3.js","assets/fonts-DqUf-Acj.js","assets/__vite-browser-external-ShjA4lg0.js","assets/editor-CNT_CpYq.js","assets/esm-BgfgZCs3.js","assets/tauri-Bxf_VQl8.js","assets/tabs-C3fUhqXY.js","assets/index-BX01zvqB.css","assets/dist-js-B9hFgdKT.js","assets/core-DvP7TsGo.js"])))=>i.map(i=>d[i]);
import{t as e}from"./preload-helper-Dd-HcVz_.js";import{n as t,t as n}from"./tauri-Bxf_VQl8.js";function r(e,t,n,r){return e?.type===`text`?n||(r.push({type:`text-start`,id:t}),!0):e?.type===`tool_use`&&e.id&&e.name?(n&&r.push({type:`text-end`,id:t}),r.push({type:`tool-input-start`,toolCallId:e.id,toolName:e.name,providerExecuted:!0,title:e.name}),!1):(e?.type===`thinking`&&r.push({type:`reasoning-start`,id:`reasoning-${t}`}),n)}function i(e,t,n,r){return e?.type===`text_delta`&&e.text?(n||=(r.push({type:`text-start`,id:t}),!0),r.push({type:`text-delta`,id:t,delta:e.text}),n):(e?.type===`thinking_delta`&&e.text&&r.push({type:`reasoning-delta`,id:`reasoning-${t}`,delta:e.text}),n)}function a(e,t,n,a){switch(e.type){case`content_block_start`:return r(e.content_block,t,n,a);case`content_block_delta`:return i(e.delta,t,n,a);case`message_stop`:return n&&=(a.push({type:`text-end`,id:t}),!1),a.push({type:`finish-step`}),n;default:return n}}function o(e,t,n,r){if(n&&=(r.push({type:`text-end`,id:t}),!1),e.is_error)r.push({type:`error`,errorText:e.result??`Claude CLI error`}),r.push({type:`finish`,finishReason:`error`});else{let t=e.stop_reason===`end_turn`?`stop`:`other`;r.push({type:`finish`,finishReason:t})}return n}function s(e,t,n){let r=[];if(e.type===`system`||e.type===`rate_limit_event`)return{chunks:r,textStarted:n};if(e.type===`assistant`&&e.message?.content){let i=e.message.content.filter(e=>e.type===`text`&&e.text).map(e=>e.text).join(`
`);i&&(n||=(r.push({type:`text-start`,id:t}),!0),r.push({type:`text-delta`,id:t,delta:i}))}else e.type===`stream_event`&&e.event?n=a(e.event,t,n,r):e.type===`result`&&(n=o(e,t,n,r));return{chunks:r,textStarted:n}}function c(e,t,n){if(e)return{chunks:[],shouldNullSession:!1};let r=[];return n&&r.push({type:`text-end`,id:t}),r.push({type:`error`,errorText:`Agent process exited unexpectedly.`}),r.push({type:`finish-step`}),r.push({type:`finish`,finishReason:`error`}),{chunks:r,shouldNullSession:!0}}var l=300*1e3,u=[];function d(){let e=Date.now()-l;for(;u.length>0&&u[0].ts<e;)u.shift()}function f(){return d(),u.map(e=>`[${new Date(e.ts).toISOString()}] ${e.type}\n${JSON.stringify(e.data,null,2)}`).join(`

---

`)}function p(){u.length=0}function m(){return d(),u.length>0}function h(e){let t=e.split(`
`),n=t.pop()??``,r=[];for(let e of t){let t=e.trim();if(t)try{r.push(JSON.parse(t))}catch{}}return{lines:r,remainder:n}}var g=class{session=null;agentDef;lastSessionId=null;destroying=!1;onSessionInvalidated=null;constructor(e){this.agentDef=e.agentDef,e.initialSessionId&&(this.lastSessionId=e.initialSessionId)}async sendMessages({messages:e,abortSignal:n}){let r=[...e].reverse().find(e=>e.role===`user`)?.parts.filter(e=>e.type===`text`).map(e=>e.text).join(`
`)??``;this.session?.dead&&(this.session=null);let i=this.lastSessionId?r:`${t}\n\n
# Tool Execution via RPC

You are running inside the HaiferPencil design editor. Execute tools with the \`hooks/rpc.mjs\` helper — it reads the cached auth token for you, so no setup step.

## Short payloads — inline JSON
\`\`\`bash
node hooks/rpc.mjs describe '{"id":"0:3"}'
node hooks/rpc.mjs set_fill '{"id":"0:7","color":"#556a9d"}'
node hooks/rpc.mjs create_page '{"name":"공지사항"}'
node hooks/rpc.mjs switch_page '{"page":"공지사항"}'
\`\`\`

## Long payloads (render JSX) — @file-reference, NOT heredoc
Shell-escaping long JSX with quotes, braces, and newlines is unreliable and will waste turns. Instead:

1. Use your **Write** tool to save the JSX to a file (absolute path you choose, e.g. /tmp/design.jsx or docs/specs/images/{domain}/{domain}.jsx).
2. Pass the path with \`@\` prefix in the args JSON — rpc.mjs reads it from disk:

\`\`\`bash
node hooks/rpc.mjs render '{"jsx":"@/tmp/notice.jsx"}'
node hooks/rpc.mjs render '{"jsx":"@/tmp/section.jsx","replace_id":"0:29"}'
node hooks/rpc.mjs render '{"jsx":"@/tmp/header.jsx","parent_id":"0:3"}'
\`\`\`

The \`@\` prefix triggers file inlining in rpc.mjs. No escape gymnastics required. **Do not use heredocs, curl with -d, or any form of inline JSX in a bash command — it will break on the first \`{\` or newline.**

## Key tools
- \`render\` — JSX → nodes (use \`@path\`)
- \`describe\` — inspect nodes
- \`find_nodes\` — search by name/type
- \`batch_update\` — multiple prop changes in one call
- \`set_fill\`, \`set_text\`, \`set_layout\`, \`update_node\`
- \`create_page\`, \`switch_page\` — page management
- \`stock_photo\`, \`calc\`, \`export_image\`

IMPORTANT: Always execute tools via bash — do NOT just output text. The canvas updates only when tools actually run.
\n\n${r}`,a=this.lastSessionId?[`--resume`,this.lastSessionId,...this.agentDef.args]:[...this.agentDef.args],o=await this.spawnForPrompt(a,i);return new ReadableStream({start:e=>{let t=`text-${Date.now()}`,r=!1,i=!1;function a(n,a){i||(i=!0,a&&e.enqueue({type:`error`,errorText:a}),r&&e.enqueue({type:`text-end`,id:t}),e.enqueue({type:`finish-step`}),e.enqueue({type:`finish`,finishReason:n}),e.close())}o.onLine=n=>{if(i)return;n.session_id&&(this.lastSessionId=n.session_id);let o=s(n,t,r);r=o.textStarted;for(let t of o.chunks){if(t.type===`finish`){a(t.finishReason===`error`?`error`:`stop`);return}e.enqueue(t)}},o.onExit=()=>{if(!i){let n=c(this.destroying,t,r);for(let t of n.chunks)e.enqueue(t);i=!0,e.close()}},n?.addEventListener(`abort`,()=>{o.kill(),a(`stop`)}),e.enqueue({type:`start`}),e.enqueue({type:`start-step`})}})}async reconnectToStream(){return null}async destroy(){this.destroying=!0,this.session&&=(await this.session.kill(),null)}async spawnForPrompt(t,n){let{IS_TAURI:r}=await e(async()=>{let{IS_TAURI:e}=await import(`./src-CgJ_S7iN.js`);return{IS_TAURI:e}},__vite__mapDeps([0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22]));return r?this.spawnViaTauri(t,n):this.spawnViaWebSocket(t,n)}async spawnViaTauri(t,r){let{Command:i}=await e(async()=>{let{Command:e}=await import(`./dist-js-B9hFgdKT.js`);return{Command:e}},__vite__mapDeps([23,24])),a=[...t,r],o=i.create(this.agentDef.command,a,{encoding:`raw`}),s=``,c=null,l=null,u=!1;o.stdout.on(`data`,e=>{let t=e instanceof Uint8Array?e:new Uint8Array(e);s+=new TextDecoder().decode(t);let{lines:n,remainder:r}=h(s);s=r;for(let e of n)c?.(e)}),o.stderr.on(`data`,e=>{console.error(`[Claude ${this.agentDef.id}]`,n(e))}),o.on(`close`,()=>{u=!0,l?.()});let d=await o.spawn();return{write:e=>{d.write(Array.from(new TextEncoder().encode(e)))},kill:async()=>{await d.kill()},get dead(){return u},set dead(e){u=e},get onLine(){return c},set onLine(e){c=e},get onExit(){return l},set onExit(e){l=e}}}async spawnViaWebSocket(t,n){let{AUTOMATION_HTTP_PORT:r}=await e(async()=>{let{AUTOMATION_HTTP_PORT:e}=await import(`./src-CgJ_S7iN.js`);return{AUTOMATION_HTTP_PORT:e}},__vite__mapDeps([0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22])),i=`ws://127.0.0.1:${r}/ai/acp?${new URLSearchParams({command:this.agentDef.command,args:JSON.stringify(t)})}`,a=new WebSocket(i);a.binaryType=`arraybuffer`,await new Promise((e,t)=>{a.onopen=()=>{a.send(n),e()},a.onerror=()=>t(Error(`Cannot connect to CLI proxy at ${i}`))});let o=``,s=null,c=null,l=!1;return a.onmessage=e=>{let t=typeof e.data==`string`?e.data:new TextDecoder().decode(e.data instanceof ArrayBuffer?new Uint8Array(e.data):e.data);o+=t;let{lines:n,remainder:r}=h(o);o=r;for(let e of n){if(e.type===`session_invalidated`){let t=e.id??``;this.lastSessionId=null,this.onSessionInvalidated?.(t);continue}if(e.type===`cli_stderr`){let t=e.text??``;console.warn(`[CLI stderr] ${t}`);continue}s?.(e)}},a.onclose=()=>{l=!0,c?.()},{write:e=>{a.readyState===WebSocket.OPEN&&a.send(e)},kill:async()=>{a.close()},get dead(){return l},set dead(e){l=e},get onLine(){return s},set onLine(e){s=e},get onExit(){return c},set onExit(e){c=e}}}};export{f as a,p as i,u as n,m as o,c as r,g as t};