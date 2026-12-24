"""Break boxes on purpose and see that the local comparison in compare.py names the box that was broken.

Usage: python check_compare.py CAPTUREDIR NAME ...
"""
import collections, pathlib, random, sys

# compare.py is a script that prints; only its functions are wanted here.
exec((pathlib.Path(__file__).parent / "compare.py").read_text().split("names = sorted(")[0])
random.seed(7)
for name in sys.argv[2:]:
    x=load(name,'chromium')['boxes']; keep=usable(x); up,before,last=links(x,keep)
    kids=collections.defaultdict(list)
    for i,e in enumerate(x): kids[e['parent']].append(i)
    def sub(i):
        o=[i]
        for j in o: o+=kids[j]
        return o
    res=collections.Counter()
    pick=[i for i in keep if i>2 and x[i]['w']>10 and x[i]['h']>5]
    for t in range(150):
        i=random.choice(pick); kind=random.choice(['shift x','shift y','wider','taller','taller, page pushed'])
        y=[dict(e) for e in x]
        if kind=='shift x':
            for j in sub(i): y[j]['x']+=6
        elif kind=='shift y':
            for j in sub(i): y[j]['y']+=6
        elif kind=='wider': y[i]['w']+=6
        elif kind=='taller': y[i]['h']+=6
        else:
            b=x[i]['y']+x[i]['h']; anc=set(); p=i
            while p>=0: anc.add(p); p=x[p]['parent']
            for j,e in enumerate(y):
                if j in anc: e['h']+=6
                elif x[j]['y']>=b-0.01: e['y']+=6
        bad=[j for j in keep if max(local_errors(x,y,up,before,last,j).values())>2]
        res[kind+(' seen' if i in bad else ' at a neighbour' if bad else ' MISSED')]+=1; res[kind+' flagged']+=len(bad)
    print(name,dict(sorted(res.items())))
