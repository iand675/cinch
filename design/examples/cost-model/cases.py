"""Frozen before measurement. No test outcomes enter the fit or margin."""
import sys

FIT = [(n,-1) for n in (0,1,3,5,7,8,10,14,16,17,20,24,31,32,33,40,47,63,64,65,80,96,120,128,160,192,256,384,512,768,1024)]
CAL = [(n,-1) for n in (2,9,13,18,30,39,48,70,111,200,320,640)]
PLAIN = [(n,-1) for n in (4,6,11,12,15,19,21,23,25,29,34,41,49,56,71,79,99,127,129,255,400,513,900,1536,2048)]
PACKET = [(0,0),(1,3),(4,2),(4,4),(7,7),(8,8),(9,9),(16,8),(8,16),(15,17),(17,15),(21,4),(30,2),(32,32),(63,1),(57,7),(64,64),(127,1),(96,32),(120,8),(128,128),(254,2),(512,256),(1024,512)]
groups = {'fit':FIT,'cal':CAL,'plain':PLAIN,'packet':PACKET}
all_cases = FIT + CAL + PLAIN + PACKET
assert len(set(all_cases))==len(all_cases)
if __name__=="__main__":
    for n,m in (all_cases if len(sys.argv)==1 else groups[sys.argv[1]]):
        print(n,m)
