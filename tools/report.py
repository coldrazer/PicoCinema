"""Build a standalone offline report from recorded PICO Emulator data."""

import base64
import csv
import json
import statistics
import sys
from pathlib import Path

from analyze import analyze

root = Path(sys.argv[1])
data = []
for key, title in [
    ("720p24", "720p · 24 fps"),
    ("1080p30", "1080p · 30 fps"),
    ("2160p24", "4K · 24 fps"),
    ("paused", "Paused · 720p"),
]:
    case = root / key
    if key == "2160p24" and not case.is_dir():
        continue
    with (case / "frames.csv").open() as f:
        times = [float(row["submit_ms"]) for row in csv.DictReader(f)]
    data.append(dict(**analyze(case), title=title, frames=times))
photo = base64.b64encode((root / "720p24/theater.png").read_bytes()).decode()
# The controller trial is separate from the uninterrupted frame traces.
control = root / "controls" / "timings.csv"
section = ""
if control.exists():
    with control.open() as f:
        events = list(csv.DictReader(f))
    seeks = [r for r in events if r["action"] == "seek"]
    times_ms = [int(r["elapsed_us"]) / 1000 for r in seeks]
    err = max(abs(int(r["video_pts_us"]) - int(r["target_us"])) for r in seeks)
    bars = "".join(
        f'<div class="seek"><span>{i:02d}</span><span>{int(r["target_us"]) / 1e6:.2f} s</span>'
        f"<span>{'Paused' if r['paused'] == 'true' else 'Playing'}</span>"
        f'<i style="width:{100 * t / max(times_ms):.2f}%"></i><b>{t:.1f} ms</b></div>'
        for i, (r, t) in enumerate(zip(seeks, times_ms), 1)
    )
    section = f"""<section><h2>Seeking in the 1080p movie</h2>
    <p>The median wait was <b>{statistics.median(times_ms):.1f} ms</b> over {len(seeks)} seeks.
    The longest was <b>{max(times_ms):.1f} ms</b>. Every first frame was within
    {err / 1000:.3f} ms of its requested timestamp.</p>
    <small>Trial · Target time · Player state · Time to first submission</small>
    <div class="seeks">{bars}</div>
    <small>This separate test used the timeline and 10-second jumps with SRT captions.
    Timing starts when the app handles the request and ends when the first replacement
    frame returns from xrEndFrame. Input delivery, display latency and audio restart are excluded.</small></section>"""
version = (
    "0.3.0" if "LOAD index=" in (root / "720p24/session.txt").read_text() else "0.2.0"
)
comparison = ""
photos = ""
details = ""
if "ahb_intervals" in data[0]:
    version = "0.4.0"
    old_root = Path(__file__).resolve().parents[1] / "benchmarks/pico-0.3.0"
    with (old_root / "summary.csv").open() as f:
        baseline = {r["scene"]: r for r in csv.DictReader(f)}
    old_photo = base64.b64encode(
        (old_root / "720p24/theater.png").read_bytes()
    ).decode()
    photos = f"""
    <img hidden id="old" src="data:image/png;base64,{old_photo}" alt="Phase 3 auditorium in the emulator">
    <nav aria-label="Compare auditorium captures">
    <button onclick="switchRoom(false)" id="after" aria-pressed="true">Phase 4</button>
    <button onclick="switchRoom(true)" id="before" aria-pressed="false">Phase 3</button>
    </nav>"""
    details = f"""<p>All <b>{sum(d["ahb_intervals"] for d in data):,} intervals</b> used imported Android hardware buffers.
    The app held zero bytes of decoded video in its CPU frame buffers during these samples.
    Copies inside the driver or emulator are outside the measurement.</p>"""
    if any(d["scene"] == "2160p24" for d in data):
        details += "<p>The 4K test decoded 3840 × 2160 at 24 fps from an upscale of Orbit. Phase 3 supported input up to 1080p. Eye render targets stayed at 1920 × 1920.</p>"
    rows = ""
    for d in data:
        if d["scene"] not in baseline:
            continue
        old = baseline[d["scene"]]
        for name, metric, unit in [
            ("P99 interval", "p99_ms", "ms"),
            ("Peak interval", "peak_ms", "ms"),
            ("Intervals over 25 ms", "over25", ""),
            ("CPU draw", "mean_draw_ms", "ms"),
            ("Stereo GPU", "mean_gpu_ms", "ms"),
            ("App CPU", "app_cpu_pct", "%"),
            ("App PSS", "app_pss_mib", "MiB"),
        ]:
            diff = d[metric] - float(old[metric])
            delta = f"{diff:+.3f}".rstrip("0").rstrip(".") if diff else "0"
            rows += (
                f"<tr><td>{d['title']}</td><td>{name}</td>"
                f"<td>{old[metric]} {unit}</td><td>{d[metric]} {unit}</td>"
                f"<td>{delta} {'pp' if unit == '%' else unit}</td></tr>"
            )
    seeks_text = ""
    if control.exists():
        with (old_root / "controls/timings.csv").open() as f:
            prior = [
                int(r["elapsed_us"]) / 1000
                for r in csv.DictReader(f)
                if r["action"] == "seek"
            ]
        then, now = statistics.median(prior), statistics.median(times_ms)
        seeks_text = f"""<p>Median seek time went from <b>{then:.1f} ms</b> to <b>{now:.1f} ms</b> ({(now / then - 1) * 100:+.1f}%).
        The longest seek went from {max(prior):.1f} to {max(times_ms):.1f} ms.</p>"""
    ultra = root / "controls-4k/timings.csv"
    if ultra.is_file():
        with ultra.open() as f:
            trials = [r for r in csv.DictReader(f) if r["action"] == "seek"]
        delays = [int(r["elapsed_us"]) / 1000 for r in trials]
        gap = max(abs(int(r["video_pts_us"]) - int(r["target_us"])) for r in trials)
        section += f"""<section><h2>Seeking in the 4K movie</h2>
        <p>Across {len(trials)} seeks at 3840 × 2160, the median was <b>{statistics.median(delays):.1f} ms</b> and the longest was <b>{max(delays):.1f} ms</b>. The largest timestamp error was {gap / 1000:.3f} ms.</p>
        <small>Phase 4 only · 24 fps · up to 96 frames between keyframes · 9 paused and 6 playing. The source frame rate and keyframe positions differ from the 1080p file.</small></section>"""
    comparison = f"""<section><h2>Phase 3 vs Phase 4</h2>{seeks_text}
    <p>Both releases used the same emulator and matching files for the shared tests. The camera angle changed slightly. The room and video path changed together. One run per scene cannot isolate the cost of either change.</p>
    <div class="scroll"><table><tr><th>Scene</th><th>Metric</th><th>Phase 3</th><th>Phase 4</th><th>Change</th></tr>{rows}</table></div>
    <small>CPU change is in percentage points. The 1080p test used a local file without subtitles. The 720p test included WebVTT captions. The paused view included the controls.</small></section>"""
html = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>PicoCinema • PICO Emulator screening report</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#100f15;color:#f6f3ee;font:16px/1.55 system-ui,sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1090px;padding:0 26px 48px;margin:auto}header,nav,.row{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
header{padding:26px 0;color:#ecc68f;font:600 13px monospace;letter-spacing:2px;text-transform:uppercase}
header b{color:#fff6e0}img[hidden]{display:none}img{width:100%;border-radius:12px;display:block}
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
.seeks{margin:18px 0}.seek{display:grid;grid-template-columns:2em 5em 5em 1fr 6em;gap:6px;align-items:center;font-size:clamp(11px,2vw,15px);padding:5px 0}.seek i{background:#ffca89;height:8px;border-radius:4px}.seek b{text-align:right}.seek span:first-child{color:#a5a1b3}
@media(max-width:480px){.seek{grid-template-columns:1.6em 4.3em 4em 1fr 5.4em;gap:3px}header{font-size:10px}h1{font-size:30px}}
</style>
<main>
<header><b>▶ &nbsp; P I C O C I N E M A</b><span>Screening report &nbsp; / &nbsp; @@VERSION@@</span></header>
<img id="new" src="data:image/png;base64,@@IMAGE@@" alt="A frame from Orbit playing in the red velvet theater on the PICO Emulator">
<div class="row" style="margin-top:12px"><small>PICO Emulator capture · Orbit · 1280 × 720 · 24 fps</small>@@PHOTOS@@</div>
<h1>PICO Emulator performance</h1>
<p>Rust · OpenXR · Vulkan · Android MediaCodec · AAudio<br>
Each trial measures 3,600 consecutive stereo submissions after 180 warmup intervals. The 1080p file is an upscale of the same 24-second film, converted to 30 fps for decoder testing.</p>
@@DETAILS@@
<section><div class="row"><h2>Frame pacing</h2><nav id="choices"></nav></div>
<div class="cards" id="cards"></div>
<canvas id="plot" aria-label="Raw intervals between completed OpenXR submissions"></canvas>
<div id="read"></div>
<small>Vertical axis in milliseconds. The dashed guides mark 16.67 ms and the 25 ms spike threshold. Each dot above that threshold is one recorded interval.</small></section>
@@COMPARISON@@
@@CONTROL@@
<section><h2>Measured results</h2><div class="scroll"><table id="stats"></table></div>
<p>Movie rate counts changes in the video frame serial across submissions, including loop transitions. Video serials skipped counts frames produced by the decoder that never appeared in a sampled submission. Repeated video frames are expected on a 60 Hz view.</p>
<small>GPU timings come from timestamps spanning both eyes on the previous use of each swapchain image. CPU is the app process alone with one virtual core equal to 100%. Memory is app PSS after capture. Launch is Android activity TotalTime.</small></section>
<section><h2>Measurement limits</h2>
<p>The app counts completed OpenXR submissions. The profiler did not supply application FPS. PICO CLI returned FAIL in its SPR check using a 90 fps fallback on this 60 Hz emulator. These measurements do not establish displayed FPS or headset performance.</p>
<p>Audio counters are reported by AAudio at completed loop boundaries. Presentation timestamps are used for playback scheduling. Physical speaker output and end-to-end lip sync require a headset test.</p>
<small>PICO Emulator · guest 6.3.2 · Android API 36 · ARM64 · 1920 × 1920 per eye</small></section>
<footer><small><a style="color:inherit" href="https://github.com/coldrazer/PicoCinema/tree/main/benchmarks">Raw measurements and test method</a> · <a style="color:inherit" href="https://coldrazer.github.io/PicoCinema/">Download PicoCinema</a></small></footer>
</main><script>
const trials=@@DATA@@,el=id=>document.getElementById(id),canvas=el("plot"),ctx=canvas.getContext("2d");
const metrics=[['submission_hz','XR submissions / s'],['video_changes_hz','Movie frame changes / s'],['skipped_serials','Video serials skipped'],['p50_ms','Median interval · ms'],['p95_ms','P95 interval · ms'],['p99_ms','P99 interval · ms'],['peak_ms','Peak interval · ms'],['over25','Intervals over 25 ms'],['mean_draw_ms','Mean CPU draw · ms'],['mean_gpu_ms','Mean stereo GPU · ms'],['app_cpu_pct','App CPU · %'],['app_pss_mib','App memory · MiB'],['startup_ms','Activity launch · ms'],['loops','Complete playthroughs logged'],['audio_frames_complete','PCM frames in complete loops'],['end_xruns','Audio xruns in complete loops'],['cli_verdict','PICO CLI verdict']];
function switchRoom(old){
 el('old').hidden=!old;el('new').hidden=old;
 el('before').setAttribute('aria-pressed',old);el('after').setAttribute('aria-pressed',!old);
}
if('ahb_intervals' in trials[0])metrics.push(['ahb_intervals','Imported intervals'],['max_host_video_bytes','Peak CPU video bytes per frame']);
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
    html.replace("@@IMAGE@@", photo)
    .replace("@@VERSION@@", version)
    .replace("@@CONTROL@@", section)
    .replace("@@COMPARISON@@", comparison)
    .replace("@@PHOTOS@@", photos)
    .replace("@@DETAILS@@", details)
    .replace("@@DATA@@", json.dumps(data, separators=(",", ":")))
)
