/* SPDX-License-Identifier: Apache-2.0 */
#include <stdio.h>
#include <unistd.h>
/* serde_json-style JSON nesting depth of stdin; prints "depth bytes". */
int main(void){static unsigned char b[1<<20];long open=0,deep=0;long long n=0;int s=0,e=0;ssize_t r;
while((r=read(0,b,sizeof b))>0){n+=r;for(ssize_t i=0;i<r;i++){unsigned char c=b[i];
if(s){if(e)e=0;else if(c=='\\')e=1;else if(c=='"')s=0;}
else if(c=='"')s=1;else if(c=='['||c=='{'){if(++open>deep)deep=open;}else if(c==']'||c=='}'){if(open>0)open--;}}}
printf("%ld %lld\n",deep,n);return 0;}
