#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
# usage: discover_loop.sh <worktree> <runs> <logdir>
cd "$1/scripts/tests" || exit 2
i=0; red=0
while [ $i -lt "$2" ]; do
  i=$((i+1))
  if python3 -m unittest test_check_lean_audits > "$3/run-$i.log" 2>&1; then :; else red=$((red+1)); echo "RED run $i"; fi
done
echo "module runs=$2 red=$red"
