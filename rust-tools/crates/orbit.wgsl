// Analytic hinged shell and release field. Coordinates are measured in
// viewport heights with +Y up, keeping the sphere round at any aspect ratio.
@group(0) @binding(0) var<uniform> params: vec4<f32>;
const TAU: f32 = 6.283185307;
const ICE = vec3<f32>(0.75, 0.95, 1.0);
const BLUE = vec3<f32>(0.085, 0.57, 1.0);
const LILAC = vec3<f32>(0.70, 0.42, 1.0);

@vertex
fn vs_main(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((id << 1u) & 2u), f32(id & 2u));
    return vec4(xy * 2.0 - 1.0, 0.0, 1.0);
}

fn rot(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2(p.x*cos(a)-p.y*sin(a), p.x*sin(a)+p.y*cos(a));
}
fn line(x: f32, w: f32) -> f32 { return exp(-abs(x)/w); }
fn sat(x: f32) -> f32 { return clamp(x,0.0,1.0); }
fn sq(x: f32) -> f32 { return x*x; }
fn random(v: vec2<f32>) -> vec3<f32> {
    var q = fract(v.xyx*vec3(0.1031,0.11369,0.13787));
    q += dot(q,q.yzx+19.19);
    return fract((q.xxy+q.yxx)*q.zyx);
}
fn glint(v: vec2<f32>, w: f32) -> f32 {
    let p = abs(v)/w;
    return exp(-dot(p,p)*11.0) + exp(-min(p.x,p.y)*32.0 - length(p)*2.4);
}
fn starfield(p: vec2<f32>, t: f32, scale: f32, sparsity: f32) -> f32 {
    let cells = p*scale;
    let h = random(floor(cells));
    let v = fract(cells)-0.18-h.xy*0.64;
    let flicker = 0.64+0.36*sin(t*4.0+h.z*158.0);
    let d = length(v);
    let w = scale*(0.00036+0.00092*h.y);
    return step(sparsity,h.z)*flicker*(line(d,w) + 0.1*line(d,w*3.0)
        + step(0.94,h.z)*glint(v,w*4.3));
}

// A particle occupies one sector of an annulus in polar space. Its
// azimuth and travel vary with depth; tails grow with radial velocity.
fn jets(p: vec2<f32>, r: f32, tm: f32, count: f32, seed: f32, spin: f32) -> f32 {
    let sector = (atan2(p.y,p.x)/TAU + 0.5 + spin*r)*count;
    let h = random(vec2(floor(sector),seed));
    let dist = abs(fract(sector)-0.5)*TAU*max(r,0.035)/count;
    let age = tm - h.z*0.26;
    let v = 0.43+1.38*h.x;
    let head = age*v/(1.0+max(age,0.0)*0.72);
    let delta = head - r;
    let width = 0.00036+0.00128*sq(h.y);
    let tail = 0.004+0.048*sq(h.x)*exp(-age*1.7);
    let streak = line(dist,width)*line(delta,select(width,tail,delta>0.0));
    return (streak + step(0.81,h.y)*glint(vec2(dist,delta),width*3.4))
        *smoothstep(0.0,0.12,age)*(1.0-smoothstep(0.46,1.48,age));
}
fn orbit(p:vec2<f32>, t:f32, radius:f32, slant:f32, hue:vec3<f32>) -> vec3<f32> {
    let v = rot(p,slant)*vec2(1.0,3.65);
    let d = length(v)-radius;
    let a = atan2(v.y,v.x);
    let head = fract(a/TAU + t);
    let arc = 0.07+0.82*pow(head,4.0);
    let focus = rot(vec2(radius,0.0),-TAU*t);
    let sparkle = glint((v-focus)/vec2(1.0,3.65),0.012);
    return hue*(line(d,0.0014)+line(d,0.008)*0.18)*arc + ICE*sparkle;
}

fn shell(pos:vec2<f32>, side:f32, opening:f32, tilt:f32, power:f32, accent:vec3<f32>) -> vec4<f32> {
    // Orthographic ray against a hemisphere rotating around a rear pin.
    let a = side*tilt - opening*select(0.39,1.08,side>0.0);
    let sn = sin(a);
    let cs = cos(a);
    let center = -0.90*(sn-sin(side*tilt));
    let q = vec2(pos.x,side*pos.y-center);
    let dd = dot(q,q);
    if(dd>=1.0){return vec4(0.0);}
    let z = sqrt(1.0-dd);
    let local = rot(vec2(q.y,z),-a);
    let bevel = 1.0-smoothstep(0.984,1.0,dd);
    if(local.x<0.0){
        // Flat rim around a recessed luminous inner bowl.
        if(sn>=-0.0001){return vec4(0.0);}
        let disk = vec2(q.x, q.y/sn);
        let d = length(disk);
        if(d>1.0){return vec4(0.0);}
        var inner = mix(vec3(0.03,0.038,0.088),vec3(0.24,0.31,0.49),0.5+0.5*disk.y);
        inner *= 0.42+0.58*smoothstep(0.81,0.97,d);
        inner += BLUE*(line(d-0.81,0.04)+line(d-0.63,0.012)*0.7);
        inner += ICE*(line(d-0.91,0.012)+line(d-0.985,0.014));
        inner += mix(BLUE,ICE,0.43)*power*exp(-d*d*3.4)*1.08;
        return vec4(inner,bevel*(1.0-smoothstep(0.981,1.0,d)));
    }

    let n = vec3(q.x,side*q.y,z);
    let key = sat(dot(n,normalize(vec3(-0.54,0.72,0.54))));
    let rim = pow(1.0-z,2.2);
    let u = local.x;
    let facing = vec2(q.x,local.x);
    var enamel = mix(vec3(0.18,0.22,0.39),vec3(1.0,0.99,1.0),sat(0.08+0.71*z+0.19*key-0.21*q.x-0.19*q.y));
    if(side>0.0) {
        enamel = mix(vec3(0.084,0.018,0.24),vec3(0.47,0.209,0.91),sat(key*0.78+z*0.28));
        enamel += vec3(0.16,0.07,0.21)*line(u-0.18,0.14);
        // Swept rose side inlays and an original four-point compass mark.
        let wing = rot(vec2(abs(q.x)-0.765,u-0.60),-0.68);
        let inset = length(wing*vec2(4.7,2.63));
        enamel = mix(enamel,vec3(0.125,0.025,0.22),1.0-smoothstep(1.0,1.05,inset));
        enamel = mix(enamel,vec3(1.0,0.12,0.57)*(0.45+0.66*key),1.0-smoothstep(0.88,0.93,inset));
        enamel += vec3(1.0,0.49,0.88)*line(inset-0.96,0.034)*0.79;
        let mark = abs(vec2(q.x,u-0.535));
        let facet = sqrt(mark.x*0.85)+sqrt(mark.y);
        enamel = mix(enamel,vec3(0.96,0.94,1.0),1.0-smoothstep(0.409,0.436,facet));
        enamel += LILAC*line(facet-0.43,0.056)*0.42;
    }
    let spec = sat(dot(n,normalize(vec3(-0.455,0.60,0.678))));
    let rail = line(n.y+0.24*n.x-0.63,0.052)*smoothstep(0.1,0.76,-n.x);
    enamel += vec3(0.84,0.82,1.0)*(pow(spec,56.0)*0.42+pow(spec,272.0)*0.7+rail*0.57);
    enamel += mix(ICE,accent,0.32)*(rim*0.79+line(z-0.21,0.092)*0.32);
    // Machined equator and separate circular release lock.
    let belt = 1.0-smoothstep(0.075,0.088,u);
    let metal = vec3(0.038,0.04,0.078)+vec3(0.19,0.20,0.29)*(rim+line(u-0.064,0.008)+key*0.28);
    enamel = mix(enamel,metal,belt);
    enamel += ICE*line(u-0.092,0.008)*0.48;
    enamel += BLUE*line(u-0.012,0.021)*(0.16+power*1.65);
    enamel += ICE*power*line(u,0.007)*1.53;
    let lock = length(facing);
    var dial = metal+ICE*line(lock-0.215,0.009)*0.65;
    dial = mix(dial,vec3(0.64,0.67,0.82)+vec3(0.27)*key,1.0-smoothstep(0.168,0.18,lock));
    dial += ICE*line(lock-0.184,0.009)*0.7;
    dial = mix(dial,mix(vec3(0.09,0.08,0.20),BLUE,0.18+power),1.0-smoothstep(0.13,0.145,lock));
    dial += vec3(0.86,0.95,1.0)*(line(lock-0.11,0.008)+0.82*exp(-sq(lock/0.092))*(0.61+power*2.4));
    enamel = mix(enamel,dial,(1.0-smoothstep(0.235,0.25,lock))*(1.0-smoothstep(0.03,0.38,opening)));
    return vec4(enamel,bevel);
}

fn ring(r:f32, rad:f32, w:f32, hue:vec3<f32>) -> vec3<f32> {
    let d=r-rad;
    return hue*(line(d,w)*0.9+line(d,w*6.0)*0.25)+ICE*line(d,w*0.45);
}
fn release(p:vec2<f32>, r:f32, t:f32, hue:vec3<f32>) -> vec3<f32> {
    let a = atan2(p.y,p.x+0.0000001);
    let k = max(0.0,t-1.08);
    let front = 1.32*(1.0-exp(-1.86*k));
    let v = r-front;
    let d = v + 0.017*sin(a*7.0-k*6.0)+0.008*sin(a*15.0+t*7.2);
    let stream = sin(a*5.0-r*8.3+t*2.7+sin(a*4.0-r*5.0)*0.58);
    let thin = line(stream-0.54,0.065);
    let lift = exp(-abs(d+0.08)*5.0);
    let taper = smoothstep(-0.05,0.3,-v+0.15)*smoothstep(0.0,0.16,r)*lift;
    var c = mix(hue,BLUE,0.42)*(thin+0.36*line(stream,0.49))*taper;
    c += ICE*line(stream-0.69,0.028)*taper*0.8;
    c += ring(r,front,0.0024,hue)*0.52 + ring(r,front*0.86,0.0016,BLUE)*0.38;
    c += mix(hue,BLUE,0.69)*line(d,0.024)*0.41;
    c += ICE*line(d,0.0021)*0.81;
    c += ICE*jets(p,r,t-0.98,286.0,81.0,0.023);
    c += hue*jets(p,r,t-1.07,525.0,25.0,-0.068)*1.4;
    c += BLUE*jets(p,r,t-1.19,351.0,14.0,0.15);
    return c*smoothstep(1.07,1.19,t);
}

fn shade(pixel:vec4<f32>) -> vec4<f32> {
    let uv = pixel.xy/params.xy;
    let t = params.z;
    let hue = mix(LILAC,vec3(0.19,1.0,0.7),step(0.0,params.w));
    let p = (uv-0.5)*vec2(params.x/params.y,-1.0);
    let r = length(p);
    let a = atan2(p.y,p.x+0.0000001);
    let breath = smoothstep(0.0,0.60,t);
    let charge = smoothstep(0.48,1.06,t);
    let opening = smoothstep(0.79,1.28,t);
    let drift = max(t-1.14,0.0);
    let size = 0.17*(0.89+0.11*breath+0.045*charge);
    let glow = mix(BLUE,hue,0.8);
    // Deep atmospheric stage, two tilted particle orbits, bright wisps.
    var bg=vec3(0.014,0.018,0.047)+hue*0.046;
    bg += glow*(0.265*exp(-6.0*r)+0.051*line(r-0.34,0.12));
    let dust=starfield(rot(p,0.04*t),t,27.0,0.44)+starfield(p+vec2(-0.01,0.055)*t,t,13.0,0.82);
    bg += mix(ICE,hue,0.44)*dust;
    let disk = r+0.015*sin(5.0*a+t)+0.01*sin(3.0*a-t);
    bg += glow*line(disk-0.246,0.037)*0.16;
    let rays = pow(sat(sin(11.0*a+0.8*t)),28.0)+0.56*pow(sat(cos(a*21.0-t*1.14)),32.0);
    bg += mix(hue,BLUE,0.52)*rays*exp(-r*5.5)*charge*1.8;
    bg += hue*jets(p,r,0.66-t*0.57,318.0,72.0,0.22)*0.62;
    bg += orbit(p,t*0.71,0.305,-0.37,hue);
    bg += orbit(p,0.46-t*0.49,0.272,0.45,BLUE);
    bg += orbit(p,t*0.82,0.323,-0.37,ICE)*0.28;
    let theta = 0.25*(1.0-breath)-0.11+0.1*opening;
    let pos=rot(p-vec2(0.0,-0.032*(1.0-breath)+0.009*sin(t*5.3)),theta)/size;
    let angle=0.22-0.15*breath;
    if (t<1.73 && length(pos)<3.5) {
        // Release recoil follows the hinge motion. The two halves travel out
        // independently until hidden behind the expanding aperture.
        let up = shell(rot(pos-vec2(-2.3,3.7)*drift,drift*3.2),1.0,opening,angle,charge,hue);
        let down = shell(rot(pos-vec2(1.3,-2.8)*drift,-drift*2.4),-1.0,opening,angle,charge,hue);
        let solid = (1.0-smoothstep(1.235,1.49,t))*smoothstep(0.0,0.19,t);
        bg = mix(bg,down.rgb,solid*down.a);
        bg = mix(bg,up.rgb,solid*up.a);
    }
    let lens=vec2(pos.x,pos.y+sin(angle))*size;
    let core=length(lens);
    let flash=exp(-sq((t-1.265)/0.155));
    var light=ICE*line(lens.y,0.0015)*line(lens.x,0.22)*(charge*0.54+flash);
    light+=BLUE*line(lens.y,0.021)*line(lens.x,0.19)*opening;
    light+=ICE*glint(lens,0.053)*charge;
    light+=mix(BLUE,ICE,0.57)*exp(-core*12.5)*flash*1.79;
    light+=ICE*exp(-core*31.0)*opening*1.18;
    bg += light;
    // The release wave clears the actual interface from the center out.
    let front=(length(params.xy/params.y)*0.5+0.22)*smoothstep(1.32,2.56,t);
    let edge=r-front+(sin(a*6.0+t*4.0)*0.018+sin(a*13.0-r*4.0)*0.006)*smoothstep(0.04,0.28,front);
    let coverage=mix(1.0,smoothstep(-0.09,0.071,edge),smoothstep(1.34,1.64,t));
    var fx=vec3(0.0);
    if(t>1.06) {
        fx=release(p,r,t,hue);
        fx+=(ring(edge,0.0,0.0023,hue)+BLUE*line(edge,0.037)*0.43)*smoothstep(1.29,1.58,t);
        fx+=ICE*flash*exp(-r*9.0)*0.56;
        fx+=BLUE*line(r,0.064)*exp(-sq((t-1.49)/0.105))*0.68;
    }
    // A final current bends to the replay button, leaving no idle animation.
    if(t>1.87) {
        let u=sat((t-1.87)/1.05);
        let tip=vec2(0.5*params.x/params.y,0.5)-vec2(29.0,27.0)*abs(params.w)/params.y;
        let a1=sat(p.x/tip.x);
        let trailY=tip.y*(a1+0.26*sin(a1*3.14159));
        let travel=u-a1;
        let band=smoothstep(0.0,0.038,travel)*exp(-max(travel,0.0)*6.0)*smoothstep(0.0,0.26,a1);
        let delta=p.y-trailY;
        fx+=hue*(line(delta,0.006)+line(delta-0.016*sin(13.0*a1),0.0017))*band;
        fx+=ICE*line(delta,0.0014)*band;
        let head=vec2(tip.x*u,tip.y*(u+0.26*sin(u*3.14159)));
        fx+=ICE*glint(p-head,0.051)*smoothstep(0.0,0.20,u);
        fx+=hue*starfield(p-vec2(0.28,0.15)*t,t,23.0,0.42)*band*line(delta,0.077);
        fx+=hue*jets(p-tip,length(p-tip),t-2.78,78.0,4.0,0.01);
    }
    fx *= 1.0-smoothstep(2.92,3.35,t);
    // Compress bright areas gently to retain blue detail on the inner rim.
    let raw=sat(coverage)*bg+fx;
    let col=min(raw,vec3(0.83))+0.17*(1.0-exp(-max(raw-0.83,vec3(0.0))/0.17));
    let alpha=max(coverage,sat(max(fx.r,max(fx.g,fx.b))));
    return vec4(clamp(col,vec3(0.0),vec3(alpha)),alpha);
}

@fragment
fn fs_main(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    return shade(pixel);
}

// Convert straight gamma color only for sRGB targets, then premultiply.
@fragment
fn fs_srgb(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let value=shade(pixel);
    let c=value.rgb/max(value.a,0.00001);
    let linear=select(pow((c+0.055)/1.055,vec3(2.4)), c/12.92,c<=vec3(0.04045));
    return vec4(linear*value.a,value.a);
}
