import math, random, struct, zlib, sys
out=sys.argv[1]
def png(name,w,h,f):
    raw=b''.join(b'\0'+bytes(c for x in range(w) for c in f(x,y)) for y in range(h))
    ch=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    open(f'{out}/{name}.png','wb').write(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+ch(b'IDAT',zlib.compress(raw,6))+ch(b'IEND',b''))
mix=lambda a,b,t: tuple(a[i]+(b[i]-a[i])*t for i in range(3))
def ridge(seed,base,amp):
    r=random.Random(seed); p=[(r.uniform(.6,1.4)*k,r.uniform(0,6.28),1/k**1.05) for k in (1,2,3,5,8,13,21,34,55)]
    return lambda u: base+amp*sum(math.sin(u*6.28*f+ph)*a for f,ph,a in p)
def land(w,h,seed,sky,hills,sun,water):
    R=[ridge(seed+i,.46+.095*i,.045+.008*i) for i in range(len(hills))]
    rows=[[r(x/w)*h for x in range(w)] for r in R]; rnd=random.Random(seed)
    stars={(rnd.randrange(w),rnd.randrange(int(h*.45))) for _ in range(w*h//5200)}
    def f(x,y):
        t=min(1,y/(h*.62)); n=(t*(len(sky)-1)); i=min(int(n),len(sky)-2); c=mix(sky[i],sky[i+1],n-i)
        d=math.hypot(x-sun[0]*w,y-sun[1]*h)/w
        if d<sun[2]: c=sun[3]
        else: c=mix(c,sun[3],max(0,.5-(d-sun[2])*2.6)*.7)
        if (x,y) in stars and d>.2: c=mix(c,(255,255,255),.7)
        for r,col in zip(rows,hills):
            if y>r[x]: c=mix(col,mix(col,sky[-1],.35),max(0,1-(y-r[x])/(h*.10))*.35)
        if y>h*.86:
            m=.5+.5*math.sin(y*1.7+math.sin(x*.021+y*.3)*2); c=mix(water,sky[-1],m*.28*(1-(y-h*.86)/(h*.14)*.6))
        return tuple(max(0,min(255,int(v+rnd.uniform(-1.2,1.2)))) for v in c)
    return f
png('lake',960,640,land(960,640,4,[(18,28,58),(52,62,112),(196,112,120),(246,184,128)],[(88,74,118),(58,54,92),(34,36,64),(18,21,38)],(.67,.42,.035,(255,232,190)),(40,40,70)))
png('camp',900,675,land(900,675,11,[(120,176,214),(176,210,226),(232,232,214)],[(150,182,186),(98,146,132),(58,108,86),(30,66,54)],(.25,.2,.03,(255,252,232)),(96,140,150)))
def face(bg,skin,hair,top,long):
    def f(x,y):
        s=256; x=(x+.5)/s-.5; y=(y+.5)/s-.5
        if ((x/.40)**2+((y-.50)/.27)**2)<1: c=top
        elif abs(x)<.07 and .06<y<.3: c=tuple(v*.88 for v in skin)
        else: c=bg
        if long and abs(x)<.235-.05*max(0,y) and -.12<y<.27 and not(abs(x)<.12 and y>.12): c=hair
        if ((x/.17)**2+((y+.04)/.205)**2)<1: c=skin
        if ((x/.215)**2+((y+.12)/.20)**2)<1 and y<-.07-.35*abs(x-.05): c=hair
        for ex in(-.065,.065):
            if math.hypot(x-ex,y+.02)<.0145: c=(40,34,40)
        if abs(math.hypot(x,y-.03)-.055)<.0065 and y>.055: c=(150,70,70)
        return tuple(int(v) for v in c)
    return f
for n,a in {'a':((250,190,96),(246,205,176),(66,44,40),(224,92,84),True),'b':((122,170,222),(224,178,144),(34,30,34),(250,250,246),False),'c':((156,206,170),(250,214,188),(150,84,52),(66,96,150),True),'d':((190,170,228),(214,164,128),(24,22,28),(70,70,82),False)}.items(): png(n,256,256,face(*a))
