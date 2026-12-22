'use strict';
const $ = id => document.getElementById(id);
const modes = [
  ['TIDE', '弦波干涉', '翻动任一拨码，在对应位置激发波包。按左右键让两端的波迎面相遇。'],
  ['ORBIT', '双星轨道', '按左右键切换双星、脉冲与流光，拨动开关反转对应灯的亮度。'],
  ['LIFE', '元胞宇宙', '左右键切换演化规则，拨动开关翻转对应细胞。数码管从上往下显示三代历史。'],
  ['RALLY', '光球折返', '按左键或右键发球。光球进入另一端最后三盏灯时，按同侧键击回。'],
  ['TILT', '重力光球', '左右倾斜板子控制光球，左右键施加冲量。同时按左右键校准水平。']
];
const glyph = ['3,1 17,1 14,4 6,4', '17,2 17,14 15,16 14,14 14,5', '17,18 17,30 14,27 14,19 15,17',
  '3,31 17,31 14,28 6,28', '2,18 4,17 5,19 5,27 2,30', '2,2 5,5 5,14 4,16 2,14', '3,16 6,14.5 13,14.5 16,16 13,17.5 6,17.5'];
const channels = [], digits = [];
for (let i = 15; i >= 0; i--) {
  const el = document.createElement('div');
  el.className = 'channel';
  el.innerHTML = `<i></i>${String(i).padStart(2,'0')}`;
  $('lanes').append(el);
  channels.push(el);
}
for (let i = 0; i < 8; i++) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  el.setAttribute('viewBox', '0 0 22 32');
  el.innerHTML = glyph.map(points => `<polygon points="${points}"/>`).join('') + '<circle cx="20.5" cy="29.5" r="1.6"/>';
  $('seven').append(el);
  digits.push(el.children);
}

const historyFrames = [];
let frozen = null, cursor = 0, span = 10000, previous, online = false, pending = false;
let dropped = 0, invalid = 0, lastPacket = 0;
function text(id, value) {
  if ($(id).textContent !== value) $(id).textContent = value;
}
function connection(error) {
  online = !error;
  $('error').hidden = online;
  text('error', error || '');
  text('link', !online ? '离线' : frozen ? '查看历史' : '板卡在线');
  $('link').className = !online ? '' : frozen ? 'frozen' : 'on';
  $('export').setAttribute('aria-disabled', String(!online));
  $('pause').disabled = !historyFrames.length;
}
$('export').onclick = e => { if (!online) e.preventDefault(); };
const stream = new EventSource('/stream');
stream.onmessage = e => {
  const data = JSON.parse(e.data);
  dropped = data.lost;
  invalid = data.invalid;
  if (data.error) {
    connection(data.error);
    return;
  }
  if (!data.frames.length) return;
  for (const f of data.frames) {
    if (historyFrames.length && historyFrames.at(-1).ms >= f.ms) historyFrames.length = 0;
    f.levels = Uint8Array.from(f.led, c => parseInt(c,16));
    historyFrames.push(f);
  }
  if (historyFrames.length > 1500) historyFrames.splice(0, historyFrames.length-1500);
  lastPacket = performance.now();
  if (!online) connection('');
  if (!frozen) redraw();
};
stream.onerror = () => connection('遥测服务已断开。请启动 NOVA.command，仪表将自动重连。');
setInterval(() => {
  if (online && performance.now()-lastPacket > 1800) connection('未收到新数据，请检查 USB 和板上电源。');
}, 1000);

function canvas(id) {
  const el = $(id), ctx = el.getContext('2d');
  const w = el.clientWidth, h = el.clientHeight, d = Math.min(devicePixelRatio,2);
  if (el.width !== Math.round(w*d) || el.height !== Math.round(h*d)) {
    el.width = Math.round(w*d);
    el.height = Math.round(h*d);
  }
  ctx.setTransform(d,0,0,d,0,0);
  ctx.clearRect(0,0,w,h);
  return {ctx,w,h};
}

// Rows are measurements, not an animation clock. Skip absent frames rather
// than filling a dropout with an invented sample.
function surface(list, index) {
  const {ctx:c,w,h} = canvas('terrain');
  const count = w < 550 ? 48 : 80;
  const end = list[index].ms;
  const front = h*.935;
  const shade = c.createLinearGradient(0,0,0,h);
  shade.addColorStop(0,'#204f54'); shade.addColorStop(.8,'#0f232b'); shade.addColorStop(1,'#0e1e25');
  const wire = c.createLinearGradient(0,0,0,h);
  wire.addColorStop(0,'#9de9f8'); wire.addColorStop(.34,'#74f7cd'); wire.addColorStop(.72,'#32b8b0'); wire.addColorStop(1,'#397f8f');
  const xAt = (i,v) => w*(.5 + .055*(1-v) + (.68+.2*v)*((i+.5)/16-.5));
  const floor = v => h*(.365 + .57*v);
  c.font = '10px Menlo, monospace';
  c.fillStyle = '#8aa2ad';
  c.strokeStyle = '#23323b';
  c.lineWidth = 1;
  const zero = xAt(0,1);
  for (let level = 0; level <= 15; level += 5) {
    const y = front - h*.52*level/15;
    c.textAlign = 'right';
    c.fillText(level, zero - (w < 500 ? 7 : 18), y+3);
    c.beginPath(); c.moveTo(zero-4,y); c.lineTo(xAt(15,1)+4,y); c.stroke();
  }
  for (let i=0;i<16;i++) {
    c.beginPath(); c.moveTo(xAt(i,0),floor(0)); c.lineTo(xAt(i,1),front); c.stroke();
  }
  const coords = new Float32Array(16);
  const prev = new Float32Array(16);
  let lastRow = -1, n = Math.max(0,index-245);
  for (let j = 0; j <= count; j++) {
    const v = j/count, t = end - Math.round((count-j)*240/count)*10;
    while (n < index && list[n].ms < t) n++;
    if (list[n].ms !== t) continue;
    const amplitudes = list[n].levels;
    const x = xAt(0,v), dx = xAt(1,v)-x;
    for (let i=0;i<16;i++) coords[i] = floor(v) - h*(.31+.21*v)*amplitudes[i]/15;
    const path = new Path2D();
    path.moveTo(x,coords[0]);
    for (let i=0;i<15;i++) {
      const x0 = x+dx*i;
      path.bezierCurveTo(x0+dx*.42,coords[i],x0+dx*.58,coords[i+1],x0+dx,coords[i+1]);
    }
    const panel = new Path2D(path);
    panel.lineTo(x+dx*15,front); panel.lineTo(x,front); panel.closePath();
    c.globalAlpha = .72;
    c.fillStyle = shade;
    c.fill(panel);
    c.globalAlpha = .19 + v*.68;
    c.strokeStyle = wire;
    c.lineWidth = .8 + .35*v;
    if (lastRow === j-1 && j) {
      c.beginPath();
      for (let i=0;i<16;i++) {
        c.moveTo(xAt(i,(j-1)/count),prev[i]); c.lineTo(x+dx*i,coords[i]);
      }
      c.globalAlpha *= .52; c.stroke(); c.globalAlpha /= .52;
    }
    if (j === count) {
      c.strokeStyle = '#a4ffe3'; c.lineWidth = 2;
      c.shadowColor = '#6affd9'; c.shadowBlur = 9;
    }
    c.stroke(path);
    c.shadowBlur = 0;
    prev.set(coords); lastRow = j;
  }
  c.globalAlpha = 1;
  for (let i=0;i<16;i++) {
    const x = xAt(i,1), y=coords[i];
    c.beginPath(); c.moveTo(x,y); c.lineTo(x,front+8);
    c.strokeStyle = '#58d5bc38'; c.lineWidth=1; c.stroke();
    c.beginPath(); c.arc(x,y,2.7,0,2*Math.PI);
    c.fillStyle = '#b9ffeb'; c.fill();
  }
  c.fillStyle='#8fa7ad';c.textAlign='right';
  if (w>630) c.fillText('−2.4 s',w-12,floor(0));
}

const map = document.createElement('canvas');
map.height = 16;
const palette = ['#14232c','#163540','#174650','#17555f','#19656d','#18737a','#168386','#179291',
  '#18a69c','#24b9a3','#3bcfae','#59e3bf','#81f4c4','#a1f5c1','#c4fdc2','#f5ffd2'];
function timeline(list,index) {
  const {ctx:c,w,h} = canvas('heat');
  const end = list.at(-1).ms, start = end-span+10;
  if (map.width !== span/10) map.width = span/10;
  const m = map.getContext('2d');
  m.fillStyle='#0d171d'; m.fillRect(0,0,map.width,16);
  // Coalesce identical consecutive brightness values to keep long captures cheap.
  for(let row=0;row<16;row++) {
    let value=-1, from, to;
    for(let n=Math.max(0,list.length-map.width);n<list.length;n++) {
      const f=list[n], col=(f.ms-start)/10;
      if(col<0) continue;
      if(f.levels[row]!==value || col!==to+1) {
        if(value>=0) {m.fillStyle=palette[value];m.fillRect(from,row,to-from+1,1);}
        value=f.levels[row]; from=col;
      }
      to=col;
    }
    if(value>=0) {m.fillStyle=palette[value];m.fillRect(from,row,to-from+1,1);}
  }
  c.imageSmoothingEnabled=false;
  c.drawImage(map,0,0,w,h);
  c.lineWidth=1;
  for(let row=1;row<16;row++) {c.fillStyle='#050d1266';c.fillRect(0,Math.floor(h*row/16),w,1);}
  for(let x=1;x<10;x++) {c.fillStyle='#d7eeff1f';c.fillRect(w*x/10,0,1,h);}
  const at = Math.max(1,Math.min(w-1,w*(list[index].ms-start+5)/span));
  c.fillStyle = frozen ? '#ffbf6e' : '#d3fff0';c.fillRect(at-1,0,2,h);
  $('heat').setAttribute('aria-valuemax',list.length-1);
  $('heat').setAttribute('aria-valuenow',index);
  $('heat').setAttribute('aria-valuetext',`第 ${list[index].seq} 帧`);
}
function present(f,list,index) {
  const [code,name,tip] = modes[f.mode];
  text('scene', `SCENE 0${f.mode+1}`);
  text('code', code + (f.mode===2 ? ` · R${f.rule}` : f.mode===1 ? ` · 0${f.pattern+1}` : ''));
  text('name', name);
  text('auto', f.auto?'自动巡演':'手动锁定');
  text('tip',f.mode===3 && f.seg.startsWith('77') ? '当前为自动预览。按左键或右键发球，进入末端三灯时按同侧键击回。' : tip);
  text('shortcut',f.mode===4 || !f.ready ? '长按中键 · 恢复巡演' : '同时按上下键 · 重力光球');
  text('quality',`丢帧 ${dropped}  ·  误码 ${invalid}`);
  text('frame', `#${String(f.seq).padStart(5,'0')}  /  ${frozen ? ((f.ms-list.at(-1).ms)/1000).toFixed(2)+' s' : '100 Hz'}`);
  if (previous?.speed !== f.speed) {
    [...$('bars').children].forEach((bar,i)=>bar.classList.toggle('lit',i<f.speed));
    $('bars').setAttribute('aria-label',`速度 ${f.speed} 档`);
  }
  channels.forEach((el,i)=>{
    if (previous?.levels[i] !== f.levels[i]) el.style.setProperty('--level',Math.sqrt(f.levels[i]/15));
    if (previous?.sw !== f.sw || previous?.levels[i] !== f.levels[i]) {
      const up = (f.sw>>(15-i))&1;
      el.classList.toggle('active',!!up);
      el.title=`LED${15-i} 亮度 ${f.levels[i]}/15 · SW${15-i} = ${up}`;
    }
  });
  if (previous?.seg !== f.seg) {
    digits.forEach((digit,i)=>{
      const pattern=parseInt(f.seg.slice(i*2,i*2+2),16);
      for(let n=0;n<8;n++) digit[n].classList.toggle('lit',!!(pattern & (1<<n)));
    });
    $('seven').setAttribute('aria-label',`段码 ${f.seg}`);
  }
  if (previous?.rgb !== f.rgb) {
    [17,16].forEach((led,i)=>{
      const value=f.rgb.slice(i*3,i*3+3);
      $('ld'+led).style.color='#'+value;
      text('rgb'+led, '#'+value.toUpperCase());
    });
  }
  const pos = a => [90+1.14*a[0],90-1.14*a[1]];
  if (f.ready) {
    const [x,y]=pos(f.xyz);
    const scale=Math.max(1,Math.hypot(x-90,y-90)/70);
    $('vector').setAttribute('transform',`translate(${90+(x-90)/scale} ${90+(y-90)/scale})`);
    let trail='';
    for (let i=Math.max(0,index-80);i<=index;i+=2) {
      const [u,v]=pos(list[i].xyz);
      if(Math.hypot(u-90,v-90)<=73) trail+=(trail?'L':'M')+u+' '+v;
    }
    $('trail').setAttribute('d',trail);
  }
  $('vector').setAttribute('visibility',f.ready?'visible':'hidden');
  $('sensor').classList.toggle('on',f.ready);
  text('sensor',f.ready?'ADXL362':'未检测到 IMU');
  ['x','y','z'].forEach((id,i)=>text(id,f.ready?(f.xyz[i]*.016).toFixed(3)+' g':'—'));
  text('norm',f.ready? (Math.hypot(...f.xyz)*.016).toFixed(3)+' g':'—');
  previous=f;
}
function redraw() {
  if (pending) return;
  pending=true;
  requestAnimationFrame(()=>{
    pending=false;
    const list=frozen || historyFrames;
    if(!list.length) return;
    const index=frozen?cursor:list.length-1;
    present(list[index],list,index);
    surface(list,index);
    timeline(list,index);
  });
}
function hold(value) {
  if(!historyFrames.length) return;
  frozen=value?historyFrames.slice():null;
  cursor=historyFrames.length-1;
  $('pause').querySelector('span').textContent=value?'继续':'暂停';
  $('pause-icon').firstElementChild.setAttribute('d',value?'M7 4l12 8-12 8z':'M8 5v14M16 5v14');
  connection(online?'':$('error').textContent);
  redraw();
}
function selectTime(ms) {
  if(!frozen) hold(true);
  if(!frozen) return;
  cursor=frozen.findIndex(frame=>frame.ms>=ms);
  if(cursor<0) cursor=frozen.length-1;
  redraw();
}
function seek(e) {
  const rect=$('heat').getBoundingClientRect();
  const end=(frozen||historyFrames).at(-1)?.ms;
  if(end!=null) selectTime(Math.max(end-span+10,end+(e.clientX-rect.right)/rect.width*span));
}
$('heat').onpointerdown=e=>{
  if (!e.isPrimary) return;
  $('heat').setPointerCapture(e.pointerId);
  seek(e);
};
$('heat').onpointermove=e=>{if($('heat').hasPointerCapture(e.pointerId))seek(e);};
$('heat').onkeydown=e=>{
  if(!historyFrames.length || !['ArrowLeft','ArrowRight','Home','End'].includes(e.key)) return;
  e.preventDefault();
  if(!frozen) hold(true);
  const end=frozen.at(-1).ms;
  if (e.key==='Home') return selectTime(end-span+10);
  if (e.key==='End') return selectTime(end);
  // Step through measured frames, even across gaps in the serial stream.
  const next=cursor+(e.key==='ArrowLeft'?-1:1);
  if (frozen[next] && frozen[next].ms>=end-span+10) {
    cursor=next;
    redraw();
  }
};
$('pause').onclick=()=>hold(!frozen);
document.onkeydown=e=>{
  if($('guide').open || e.repeat || e.target.closest('button,a')) return;
  if(e.code==='Space'){e.preventDefault();hold(!frozen);}
};
const tabs=document.querySelectorAll('[data-span]');
function timebase(tab) {
  tabs.forEach(t=>t.setAttribute('aria-pressed',String(tab===t)));
  span=1000*Number(tab.dataset.span);
  $('ticks').replaceChildren(...Array.from({length:6},(_,i)=>{
    const tick=document.createElement('span');
    tick.textContent=`${(i-5)*span/5000} s`;
    return tick;
  }));
  if(frozen && frozen[cursor].ms<frozen.at(-1).ms-span+10)selectTime(frozen.at(-1).ms-span+10);
  redraw();
}
tabs.forEach(tab=>tab.onclick=()=>timebase(tab));
timebase(tabs[2]);
$('help').onclick=()=>$('guide').showModal();
$('close').onclick=()=>$('guide').close();
$('guide').onclick=e=>{
  const box=$('guide').getBoundingClientRect();
  if(e.clientX<box.left||e.clientX>box.right||e.clientY<box.top||e.clientY>box.bottom) $('guide').close();
};
new ResizeObserver(redraw).observe($('terrain'));
