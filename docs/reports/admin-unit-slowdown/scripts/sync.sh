M=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a2b3dd7292a12d929/private/aus
export NO_SYNC=0
sh $M/scripts/probe.sh tip-sync tip base rdkafka_admin.c
sh $M/scripts/probe.sh base-sync 112753f1b base rdkafka_admin.c
python3 $M/scripts/cmp.py $M/run-base-sync $M/run-tip-sync 112753f1b tip | cut -c1-200
