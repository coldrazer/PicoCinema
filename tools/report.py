"""Build a standalone offline report from recorded PICO Emulator data."""

from pathlib import Path
import base64
import csv
import json
import sys
from analyze import analyze

root = Path(sys.argv[1])
data = []
for key, title in [
    ("720p24", "720p · 24 fps"),
    ("1080p30", "1080p · 30 fps"),
    ("paused", "Paused · 720p"),
]:
    case = root / key
    with (case / "frames.csv").open() as f:
        times = [float(row["submit_ms"]) for row in csv.DictReader(f)]
    data.append(dict(**analyze(case), title=title, frames=times))
photo = base64.b64encode((root / "720p24/theater.png").read_bytes()).decode()
html = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>PicoCinema • PICO Emulator screening report</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#100f15;color:#f6f3ee;font:16px/1.55 system-ui,sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1090px;padding:0 26px 48px;margin:auto}header,nav,.row{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
header{padding:26px 0;color:#ecc68f;font:600 13px monospace;letter-spacing:2px;text-transform:uppercase}
header b{color:#fff6e0}img{width:100%;border-radius:12px;display:block}
section{background:#1b1923;border:1px solid #322e38;padding:24px;border-radius:16px;margin-top:22px}
h1,h2{font-weight:540;letter-spacing:-.03em;line-height:1.14;margin:8px 0 14px}
h1{font-size:clamp(32px,5vw,56px);margin-top:32px}h2{font-size:25px}
p,small,li{color:#bebac9}small{display:block;margin-top:7px;font-size:14px}b{color:#f8cf91}
nav{justify-content:start;gap:7px}button{cursor:pointer;color:white;background:none;border:1px solid #5e5362;border-radius:8px;padding:10px 13px;font:500 14px system-ui}
button[aria-pressed=true]{background:#ffce8c;color:#2e1710;border-color:transparent}
.cards{display:grid;grid-template-columns:repeat(4,1fr);margin:26px 0 6px;gap:20px}.cards b{font-size:28px;font-weight:520;white-space:nowrap}
.scroll{overflow-x:auto}table{width:100%;border-collapse:collapse;text-align:right;font-size:15px;white-space:nowrap}td,th{padding:11px 12px;border-bottom:1px solid #39343f}
td:first-child,th:first-child{text-align:left;padding-left:0}th{font-weight:500;color:#f8cf91}
canvas{width:100%;height:240px;display:block;margin-top:14px}
#read{min-height:26px;color:#cdbda8;font:14px monospace}footer{margin-top:24px}
@media(max-width:680px){main{padding:0 12px 24px}section{padding:15px}.cards{grid-template-columns:1fr 1fr}button{font-size:12px;padding:8px}.cards b{font-size:22px}}
</style>
<main>
<header><b>▶ &nbsp; P I C O C I N E M A</b><span>Screening report &nbsp; / &nbsp; 0.2.0</span></header>
<img src="data:image/png;base64,@@IMAGE@@" alt="A frame from Orbit playing in the red velvet theater on the PICO Emulator">
<small>PICO Emulator capture · Orbit · 1280 × 720 · 24 fps</small>
<h1>One theater, three playback tests</h1>
<p>Rust · OpenXR · Vulkan · Android MediaCodec · AAudio<br>
Each trial measures 3,600 consecutive stereo submissions after 180 warmup intervals. The 1080p file is an upscale of the same 24-second film, converted to 30 fps for decoder testing.</p>
<section><div class="row"><h2>Frame pacing</h2><nav id="choices"></nav></div>
<div class="cards" id="cards"></div>
<canvas id="plot" aria-label="Raw intervals between completed OpenXR submissions"></canvas>
<div id="read"></div>
<small>Vertical axis in milliseconds. The dashed guides mark 16.67 ms and the 25 ms spike threshold. Each dot above that threshold is one recorded interval.</small></section>
<section><h2>Measured results</h2><div class="scroll"><table id="stats"></table></div>
<p>Movie rate counts changes in the video frame serial across submissions, including loop transitions. Video serials skipped counts frames produced by the decoder that never appeared in a sampled submission. Repeated video frames are expected on a 60 Hz view.</p>
<small>GPU timings come from timestamps spanning both eyes on the previous use of each swapchain image. CPU is the app process alone with one virtual core equal to 100%. Memory is app PSS after capture. Launch is Android activity TotalTime.</small></section>
<section><h2>Measurement limits</h2>
<p>The app counts completed OpenXR submissions. The profiler did not supply application FPS. PICO CLI’s SPR verdict uses a 90 fps fallback on this 60 Hz emulator. These measurements do not establish displayed FPS or headset performance.</p>
<p>Audio counters are reported by AAudio at completed loop boundaries. Presentation timestamps are used for playback scheduling. Physical speaker output and end-to-end lip sync require a headset test.</p>
<small>PICO Emulator · guest 6.3.2 · Android API 36 · ARM64 · 1920 × 1920 per eye</small></section>
<footer><small>Local report · Figures derived from the CSV files and logs bundled with the source project.</small></footer>
</main><script>
const trials=@@DATA@@,el=id=>document.getElementById(id),canvas=el("plot"),ctx=canvas.getContext("2d");
const metrics=[['submission_hz','XR submissions / s'],['video_changes_hz','Movie frame changes / s'],['skipped_serials','Video serials skipped'],['p50_ms','Median interval · ms'],['p95_ms','P95 interval · ms'],['p99_ms','P99 interval · ms'],['peak_ms','Peak interval · ms'],['over25','Intervals over 25 ms'],['mean_draw_ms','Mean CPU draw · ms'],['mean_gpu_ms','Mean stereo GPU · ms'],['app_cpu_pct','App CPU · %'],['app_pss_mib','App memory · MiB'],['startup_ms','Activity launch · ms'],['loops','Complete playthroughs logged'],['audio_frames_complete','PCM frames in complete loops'],['end_xruns','Audio xruns in complete loops'],['cli_verdict','PICO CLI verdict']];
el('stats').innerHTML='<tr><th>Metric</th>'+trials.map(d=>'<th>'+d.title+'</th>').join('')+'</tr>'+metrics.map(([key,label])=>'<tr><td>'+label+'</td>'+trials.map(d=>'<td>'+d[key]+'</td>').join('')+'</tr>').join('');
let current=0;
const cap=Math.max(32,Math.ceil(Math.max(...trials.flatMap(x=>x.frames))/5)*5);
function plot(mark=-1){
 const a=trials[current].frames,w=canvas.clientWidth,h=canvas.clientHeight,dpr=window.devicePixelRatio||1;
 canvas.width=w*dpr;canvas.height=h*dpr;ctx.scale(dpr,dpr);
 const x=i=>43+(w-64)*i/(a.length-1),y=t=>h-29-(h-46)*t/cap;
 ctx.font='12px system-ui';ctx.fillStyle='#c0b5ba';ctx.textAlign='right';
 for(let tick of [0,10,16.67,25,cap]){
  ctx.setLineDash(tick===25||tick===16.67?[5,4]:[]);ctx.strokeStyle=tick===25?'#c87465':'#534b59';
  ctx.beginPath();ctx.moveTo(43,y(tick));ctx.lineTo(w-20,y(tick));ctx.stroke();ctx.fillText(tick,37,y(tick)+4);
 }
 ctx.setLineDash([]);ctx.textAlign='center';for(let i of [0,899,1799,2699,3599])ctx.fillText(i+1,x(i),h-6);
 ctx.strokeStyle='#ffcb88';ctx.beginPath();a.forEach((v,i)=>ctx.lineTo(x(i),y(v)));ctx.stroke();
 a.forEach((v,i)=>{if(v>25||i===mark){ctx.fillStyle=i===mark?'white':'#ff867e';ctx.beginPath();ctx.arc(x(i),y(v),4,0,7);ctx.fill()}});
 el('read').textContent=mark<0?'Move over the trace to inspect an interval.':'Interval '+(mark+1)+' · '+a[mark].toFixed(3)+' ms';
}
function show(i){
 current=i;const d=trials[i];
 Array.from(el('choices').children).forEach((b,j)=>b.setAttribute('aria-pressed',i===j));
 el('cards').innerHTML=[['XR submissions / s',d.submission_hz.toFixed(2)],['P99 interval',d.p99_ms.toFixed(2)+' ms'],['Over 25 ms',d.over25],['App PSS',d.app_pss_mib.toFixed(1)+' MiB']].map(([k,v])=>'<div><small>'+k+'</small><b>'+v+'</b></div>').join('');plot();
}
trials.forEach((d,i)=>{let b=document.createElement('button');b.textContent=d.title;b.onclick=()=>show(i);el('choices').append(b)});
canvas.onpointermove=e=>plot(Math.round(Math.max(0,Math.min(1,(e.offsetX-43)/(canvas.clientWidth-64)))*3599));
canvas.onpointerleave=()=>plot();window.onresize=()=>plot();show(0);
</script></html>"""
Path(sys.argv[2]).write_text(
    html.replace("@@IMAGE@@", photo).replace(
        "@@DATA@@", json.dumps(data, separators=(",", ":"))
    )
)
