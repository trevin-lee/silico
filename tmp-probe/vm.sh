# vm.sh NAME SCRIPT: runs SCRIPT on talos for /tmp/step-read, its output in /tmp/step-scripts/NAME.log
export SILICO_VM_WORKER=stepread
~/.local/bin/silico-vm /tmp/step-read -- bash -c "$(cat "$2")" > /tmp/step-scripts/$1.log 2>&1
echo "exit $?" >> /tmp/step-scripts/$1.log
tail -3 /tmp/step-scripts/$1.log | cut -c1-200
