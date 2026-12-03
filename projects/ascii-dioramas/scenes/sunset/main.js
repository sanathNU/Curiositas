// Sunset on a beach, painted in 2D: no 3D world, just one fragment shader layering sky, sun,
// cloud streaks, a sea with its sun path, rolling foam, wet and dry sand, a rock outcrop, two palms
// and a few birds. Each layer moves by its own share of the pan (a slow drift plus the viewer's
// drag), so the flat picture still has parallax.
import { runDiorama, paintedSource, g } from '../../engine/index.js';

const CLS = { sky: 1, cloud: 2, sun: 3, sea: 4, glint: 5, foam: 6, wet: 7, sand: 8, trunk: 9, frond: 10, bird: 11, rock: 12 };

// distance from p to segment ab
const PRELUDE = /* glsl */`
float seg(vec2 p, vec2 a, vec2 b){ vec2 pa = p-a, ba = b-a; float h = clamp(dot(pa,ba)/dot(ba,ba),0.,1.); return length(pa-ba*h); }
// a palm: curved trunk from base to top, then fronds drooping from the top. Returns
// (distance to trunk minus its width, distance to fronds minus theirs); < 0 means inside.
vec2 palm(vec2 p, vec2 base, vec2 top, float bend, float size, float t, float seed){
  float dt = 1e3, df = 1e3;
  vec2 prev = base;
  for(int i=1;i<=12;i++){
    float s = float(i)/12.;
    vec2 q = mix(base,top,s)+vec2(bend*s*(1.-s),0.);
    dt = min(dt, seg(p,prev,q)-size*.018*(1.-.45*s));
    prev = q;
  }
  // fronds: arch up and out, then droop; leaflets as a saw-tooth along each frond
  for(int f=0;f<11;f++){
    float u = float(f)/10.;
    float a = 3.14159*(-.06+1.12*u)+.07*sin(t*1.1+float(f)*1.7+seed);
    vec2 dir = vec2(cos(a),.35+.65*sin(a));
    float L = size*(.24+.06*sin(float(f)*2.3+seed));
    vec2 q0 = top;
    for(int k=1;k<=9;k++){
      float s = float(k)/9.;
      vec2 q = top+vec2(dir.x*L*s, dir.y*L*s-L*.62*s*s*s*(.3+.7*abs(dir.x)));
      float w = size*(.022*(1.-s*.85)+.002)*(.35+.65*abs(sin(s*34.+float(f)*1.3)));
      df = min(df, seg(p,q0,q)-w);
      q0 = q;
    }
  }
  df = min(df, length(p-top)-size*.022); // the crown
  return vec2(dt,df);
}`;

const BODY = /* glsl */`
  float x = (vUv.x-.5)*uA, y = vUv.y;
  float HZ = .44+uPan.y*.15;                     // horizon
  float left = -uA*.5;
  vec2 sun = vec2(uA*.14, HZ+.075+.02*cos(uT*.025));

  // ---- sky: gold at the horizon, through rose and violet to deep blue; glow around the sun
  float xs = x+uPan.x*.05, yh = max(y-HZ,0.);
  c = mix(vec3(1.,.64,.33), vec3(.94,.42,.44), smoothstep(0.,.16,yh));
  c = mix(c, vec3(.48,.27,.52), smoothstep(.12,.34,yh));
  c = mix(c, vec3(.15,.13,.37), smoothstep(.3,.56,yh));
  float ds = length(vec2(xs-sun.x,y-sun.y));
  c += vec3(1.,.6,.26)*(.55*exp(-ds*7.)+.22*exp(-ds*2.2));
  cls = ${CLS.sky}.;
  if(ds<.052 && y>HZ){ c = vec3(1.35,1.02,.64)-.18*ds/.052; cls = ${CLS.sun}.; }

  // ---- clouds: long streaks, violet in shadow, gold where the sun catches their undersides
  if(y>HZ+.015){
    float xc = x+uPan.x*.15+uT*.004;
    float band = smoothstep(HZ+.03,HZ+.11,y)*(1.-smoothstep(.8,.97,y));
    float n = fbm(vec2(xc*2.2,y*14.))*.65+fbm(vec2(xc*5.3+3.,y*30.))*.35;
    float above = fbm(vec2(xc*2.2,(y+.012)*14.))*.65+fbm(vec2(xc*5.3+3.,(y+.012)*30.))*.35;
    float dens = smoothstep(.5,.66,n)*band*(.55+.45*smoothstep(.04,.13,ds));
    float lit = clamp(1.15-length(vec2(xc-uT*.004-sun.x,(y-sun.y)*1.6))*1.3,0.,1.);
    vec3 cc = mix(vec3(.36,.2,.42), vec3(1.,.56,.42), lit);
    cc += vec3(1.,.68,.3)*clamp((n-above)*7.,0.,1.)*(.35+.65*lit);   // underside rim
    c = mix(c, cc, dens);
    if(dens>.42) cls = ${CLS.cloud}.;
  }

  // ---- beach line (in the beach layer's own pan) and the swash that runs up the sand
  float xb = x+uPan.x*.75;
  float shore = .2+.035*sin(xb*2.3+.6)+.018*sin(xb*5.1+1.3);
  float edge = shore-.03*(.5+.5*sin(uT*.5+xb*1.1));   // the water's reach

  // ---- sea
  if(y<HZ && y>=edge){
    float dz = HZ-y, z = .06/(dz+.012);
    float xw = x+uPan.x*mix(.3,.65,clamp(dz/.3,0.,1.));
    c = mix(vec3(.96,.52,.33), vec3(.36,.2,.43), smoothstep(0.,.12,dz));
    c = mix(c, vec3(.12,.12,.29), smoothstep(.1,.3,dz));
    float wv = sin(z*9.-uT*1.1+fbm(vec2(xw*z*1.5,z*.8))*5.);
    c *= .85+.15*wv;
    float path = exp(-pow((xw-sun.x)/(.025+dz*.32),2.));
    c += vec3(1.,.68,.35)*path*.38*(.6+.4*wv);
    cls = ${CLS.sea}.;
    float sp = smoothstep(.72,.95,vn(vec2(xw*z*6.,z*7.-uT*1.6)))*path;
    if(sp>.25){ c = mix(c, vec3(1.3,1.,.66), sp); cls = ${CLS.glint}.; }
    // breakers rolling in, and the foam lip at the water's edge
    float h = y-shore;
    float roll = fract(h*26.+uT*.32+fbm(vec2(xb*6.,uT*.05))*.8);
    float breaker = (1.-smoothstep(0.,.09,roll))*(1.-smoothstep(.03,.09,h))*smoothstep(-.03,0.,h);
    float lip = 1.-smoothstep(0.,.012,y-edge);
    float foam = max(breaker*(.5+.5*fbm(vec2(xb*30.,y*60.))), lip);
    if(foam>.35){ c = mix(c, vec3(1.,.86,.8), foam); cls = ${CLS.foam}.; }
  }

  // ---- sand: a wet band the swash leaves behind, shining with the sky, then warm dry sand
  if(y<edge){
    float grain = fbm(vec2(xb*42.,y*70.));
    vec3 dry = vec3(.8,.52,.35)*(.72+.28*grain)*mix(.5,1.,smoothstep(0.,.15,y));
    float wet = 1.-smoothstep(0.,.045,edge-y);
    float shine = exp(-pow((xb-sun.x)/.09,2.));
    vec3 wetc = mix(vec3(.5,.3,.32), vec3(1.,.6,.38), .25+.6*shine)*(.8+.2*grain);
    c = mix(dry, wetc, wet);
    cls = wet>.5 ? ${CLS.wet}. : ${CLS.sand}.;
  }

  // ---- rocks on the right: a dark outcrop with a warm rim on the sun side, foam at its foot
  {
    float xr = x+uPan.x*.8, rx = uA*.36;
    // a low, wide outcrop: two lumps with a ragged top
    vec2 rp = vec2(xr-rx, (y-shore-.006)*3.);
    float r = min(length(rp*vec2(.8,1.))-.075, length(rp-vec2(.085,-.03))-.05);
    r -= .018*fbm(vec2(xr*14.,y*14.))+.008*sin(xr*55.);
    if(r<0. && y>shore-.03){
      float rim = smoothstep(-.02,0.,r)*clamp(-rp.x*20.+.5,0.,1.);
      c = mix(vec3(.13,.07,.11), vec3(.85,.42,.2), rim*.8);
      cls = ${CLS.rock}.;
    } else if(r<.012 && abs(y-shore)<.03){ c = mix(c, vec3(1.,.86,.8), .8); cls = ${CLS.foam}.; }
  }

  // ---- palms, nearest layer
  {
    // composed for 16:9; on narrower screens they shrink toward the left edge so the sun stays clear
    float ps = clamp(uA/1.7,.55,1.);
    vec2 p = vec2(x+uPan.x*1.2, y);
    vec2 a = palm(p, vec2(left+.16*ps,-.03), vec2(left+.36*ps,.70*ps+.1*(1.-ps)), -.10*ps, ps, uT, 0.);
    vec2 b = palm(p, vec2(left+.46*ps,-.03), vec2(left+.55*ps,.52*ps+.08*(1.-ps)), -.06*ps, .72*ps, uT+2., 3.);
    float trunk = min(a.x,b.x), frond = min(a.y,b.y);
    if(trunk<0.){ c = mix(vec3(.08,.04,.06), vec3(.6,.28,.14), smoothstep(-.012,0.,trunk)*.5); cls = ${CLS.trunk}.; }
    if(frond<0.){ c = mix(vec3(.06,.04,.07), vec3(.55,.28,.16), .25*vn(p*80.)); cls = ${CLS.frond}.; }
  }

  // ---- birds: small chevrons flapping across the sky
  for(int k=0;k<4;k++){
    float fk = float(k);
    vec2 bp = vec2(mod(uT*.012*(1.+.3*fk)+fk*.41, 2.4)*uA/1.2-uA*.5-.2, .74+.06*sin(fk*3.1)+.01*sin(uT*.4+fk));
    float flap = sin(uT*7.+fk*2.), s = .012*(1.-.15*fk);
    vec2 q = vec2(x+uPan.x*.1, y)-bp;
    float d = min(seg(q,vec2(0.),vec2(-s,flap*.6*s)), seg(q,vec2(0.),vec2(s,flap*.6*s)));
    if(d<.0022){ c = vec3(.1,.06,.12); cls = ${CLS.bird}.; }
  }`;

const rules = /* glsl */`
  if(cls<1.5){        // sky: sparse marks over the soft gradient, denser in the glow
    gl = h21(cell)>.4+L*.4 ? ${g(' ')} : L<.45?${g('.')}:L<.65?${g("'")}:L<.8?${g(':')}:${g('+')};
  } else if(cls<2.5){ // cloud streaks
    gl = mag>.12?edgeG:(L<.3?${g('-')}:L<.5?${g('=')}:L<.7?${g('~')}:${g('*')});
  } else if(cls<3.5){ // the sun
    gl = L<.85?${g('O')}:${g('@')};
  } else if(cls<4.5){ // sea: wave strokes that move with the wind field
    gl = L<.1?${g('.')}:L<.18?${g('-')}:(w>.25?${g('~')}:w<-.25?${g('-')}:${g('=')});
  } else if(cls<5.5){ // glitter on the sun path
    gl = L<.7?${g('+')}:${g('*')};
  } else if(cls<6.5){ // foam
    gl = L<.6?${g('%')}:L<.8?${g('*')}:${g('#')};
  } else if(cls<7.5){ // wet sand, a mirror
    gl = L<.3?${g('-')}:L<.55?${g('=')}:${g('~')};
  } else if(cls<8.5){ // dry sand: grain
    gl = h21(cell)>.7?${g(',')}:(L<.25?${g('.')}:L<.45?${g(':')}:${g(';')});
  } else if(cls<9.5){ // palm trunks
    gl = mag>.1?edgeG:${g('|')};
  } else if(cls<10.5){// fronds
    gl = mag>.1?edgeG:(h21(cell)>.5?${g('/')}:${g('\\')});
  } else if(cls<11.5){// birds
    gl = ${g('v')};
  } else {            // rocks
    gl = mag>.1?edgeG:(L<.15?${g(':')}:${g('#')});
  }`;

// ---------- music: dusk on the shore ----------
// 2 : 3 : 5 : 7 over a slow 16 s cycle on D: waves breathing in 2, a few mallet notes in 3, a gull
// now and then in 5, a far bell in 7.
const MUSIC = {
  tonic: 146.83, cycle: 16, volume: 2, reverb: { seconds: 5.5, wet: .4, tone: .5 },
  pad: { notes: [-12, -5, 4], gain: .035, cutoff: 700, breathe: .05 },
  voices: [
    { n: 2, inst: 'swell', freq: 900, gain: .09, rise: 3, fall: 5, accent: 1.1, wet: .2 },
    { n: 3, inst: 'mallet', notes: [7, null, 4, 9, null, 2], gain: .12, pan: -.15, decay: 3 },
    { n: 5, inst: 'chirp', freq: 1700, count: 2, gain: .03, pan: .5, prob: .3, wet: .4 },
    { n: 7, inst: 'bell', notes: [19], gain: .035, pan: -.4, prob: .25, decay: 5 },
  ],
};

runDiorama({
  music: MUSIC, duration: 40,
  title: 'Sunset', size: [1920, 1080], grid: [270, 76],
  source: paintedSource({ body: BODY, prelude: PRELUDE }),
  tilt: { focus: .38, start: .2, end: .56 },
  glyphs: {
    rules, saturation: 1.35, gain: 1.3, bg: .3,
    bgByClass: { [CLS.sky]: .9, [CLS.sun]: .95, [CLS.cloud]: .6, [CLS.sea]: .4, [CLS.glint]: .55, [CLS.foam]: .6, [CLS.wet]: .5, [CLS.sand]: .42, [CLS.trunk]: .2, [CLS.frond]: .2, [CLS.bird]: .3, [CLS.rock]: .25 },
    wind: { drift: [.16, .03] },
  },
}).catch(e => console.error(e));
