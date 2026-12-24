# Volumes by hand of a knob (a wall that's an arc turned about z) and of the part of it past
# a straight cut at distance d from the axis: a circular segment's area integrated up z.
import math
def gauss(n=40):
    xs=[];ws=[]
    for i in range(1,n+1):
        x=math.cos(math.pi*(i-0.25)/(n+0.5))
        for _ in range(100):
            p0,p1=1.0,x
            for k in range(2,n+1): p0,p1=p1,((2*k-1)*x*p1-(k-1)*p0)/k
            dp=n*(x*p1-p0)/(x*x-1); dx=p1/dp; x-=dx
            if abs(dx)<1e-16: break
        xs.append(x); ws.append(2/((1-x*x)*dp*dp))
    return xs,ws
X,W=gauss()
def integ(f,a,b,parts=40):
    s=0.0
    for i in range(parts):
        lo=a+(b-a)*i/parts; hi=a+(b-a)*(i+1)/parts; m=(lo+hi)/2; h=(hi-lo)/2
        s+=h*sum(w*f(m+h*x) for x,w in zip(X,W))
    return s
def seg(rho,d):
    return 0.0 if d>=rho else rho*rho*math.acos(d/rho)-d*math.sqrt(rho*rho-d*d)
def knob(c,r,h,bore,d):
    # substitution z=r sin t is needless: the end where segment vanishes (d=rim) is z=±h/2, sqrt-like; use t^2 map
    rho=lambda z:c+math.sqrt(r*r-z*z)
    whole=integ(lambda z:math.pi*(rho(z)**2-bore**2),-h/2,h/2)
    # map z = (h/2) sin(u) to smooth end singularities
    past=integ(lambda u:(h/2)*math.cos(u)*(seg(rho(h/2*math.sin(u)),d)-seg(bore,d)),-math.pi/2,math.pi/2)
    return whole,past
if __name__=='__main__':
    # the check: the ring of SEAMS' RING: bore 1, arc 2.5 about -0.5, half height 2.5 sin .5, y=.5
    print('RING',knob(-0.5,2.5,2*2.5*math.sin(0.5),1.0,0.5))
    for name,(c,r,h,b) in {'barrel O20/18 h14 R25':(-15,25,14,0),'barrel bored O6':(-15,25,14,3),'barrel R30':(-20,30,14,0),'ball O20 h12':(0,10,12,0),'ball O20 h12 bored':(0,10,12,3)}.items():
        rim=c+math.sqrt(r*r-h*h/4)
        for deg in (90,100,120,135,150,170):
            d=rim*math.sin(math.radians(deg))
            w,p=knob(c,r,h,b,d)
            print(f'{name} rim {rim:.6f} line at {deg}: d {d:.6f} whole {w:.6f} past {p:.6f} left {w-p:.6f}')
