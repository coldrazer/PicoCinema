// Run separately from the timing capture on a debuggable PICO emulator.
// On the bundled demo only, replace the video blob with tools/uhd.sh output.
// No network video, test API in the APK, or modifications to installed files.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';

const serial = process.argv[2];
const pkg = 'dev.coldrazer.picocinema';
const adb = (...args) => execFileSync('adb', ['-s', serial, ...args], {encoding:'utf8'}).trim();
assert.equal(adb('shell', 'getprop ro.boot.qemu'), '1');
const pid = adb('shell', 'pidof', pkg);
assert.match(pid, /^\d+$/);
const clip = readFileSync('build/uhd.mp4');
const port = adb('forward', 'tcp:0', 'localabstract:webview_devtools_remote_' + pid);
let socket;
try {
  const pages = await (await fetch('http://127.0.0.1:' + port + '/json/list')).json();
  const demo = pages.find(p => p.url === 'https://appassets.androidplatform.net/demo');
  assert(demo, 'Open the bundled demo with W then D');
  socket = new WebSocket(demo.webSocketDebuggerUrl);
  await new Promise((accept, reject) => {
    socket.onopen = accept;
    socket.onerror = reject;
  });
  let id = 0;
  function evaluate(expression) {
    return new Promise((accept, reject) => {
      const timer = setTimeout(() => reject(Error('WebView timeout')), 15000);
      socket.onmessage = event => {
        const msg = JSON.parse(event.data);
        if (msg.id !== id) return;
        clearTimeout(timer);
        if (msg.error || msg.result.exceptionDetails) reject(Error(JSON.stringify(msg).slice(0,250)));
        else accept(msg.result.result.value);
      };
      socket.send(JSON.stringify({id: ++id, method: 'Runtime.evaluate',
        params: {expression, returnByValue: true, awaitPromise: true}}));
    });
  }
  await evaluate('video.pause(); window.uhdChunks = []; true');
  for (let i=0; i<clip.length; i+=512*1024) {
    const part = clip.subarray(i,i+512*1024).toString('base64');
    await evaluate("uhdChunks.push(Uint8Array.from(atob('" + part + "'), c=>c.charCodeAt(0)))");
  }
  await evaluate(`video.loop = false;
    video.src = URL.createObjectURL(new Blob(uhdChunks, {type:'video/mp4'}));
    delete window.uhdChunks;
    video.play()`);
  const sample = () => evaluate(`(() => {
    const q = video.getVideoPlaybackQuality();
    return {time:video.currentTime, width:video.videoWidth, height:video.videoHeight,
      css:[innerWidth,innerHeight], dpr:devicePixelRatio,
      total:q.totalVideoFrames, dropped:q.droppedVideoFrames, ended:video.ended};
  })()`);
  await delay(1800);
  const start = await sample();
  assert.deepEqual([start.width,start.height],[3840,2160]);
  const t = performance.now();
  await delay(20000);
  const end = await sample();
  const seconds = (performance.now() - t)/1000;
  assert(end.time > start.time && !end.ended);
  console.log(JSON.stringify({source_sha256:createHash('sha256').update(clip).digest('hex'),
    seconds, start, end, total:end.total-start.total, dropped:end.dropped-start.dropped}, null, 2));
} finally {
  socket?.close();
  adb('forward','--remove','tcp:'+port);
}
