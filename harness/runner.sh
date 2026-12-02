# runner.sh: sourced by the harness's scripts. TINYRUST_RUNNER says where the
# Arm programs run: "native" (native.sh: armrun and the cross tcc built
# for the host, by native-setup.sh, in NATIVE_WORK) or "docker" (the
# rp2350-native-tcc image: in-container.sh, qemu-arm). Unset, it is native
# when native-setup.sh has been run, else docker.
NATIVE_WORK=${NATIVE_WORK:-$HOME/.cache/rp2350-native-work}
if [[ -z ${TINYRUST_RUNNER:-} ]]; then
	if [[ -x $NATIVE_WORK/bin/armrun && -x $NATIVE_WORK/tcc-cross-board/armv7m-tcc ]]; then
		TINYRUST_RUNNER=native
	else
		TINYRUST_RUNNER=docker
	fi
fi
export TINYRUST_RUNNER NATIVE_WORK

# tinyrust_rsrt R: the runtime archive (R = tinyrust/). runtime/librsrt.a (build.sh
# gcc, in the container: the board's) while it is newer than the runtime's
# sources; with the native runner, when it is missing or stale,
# runtime/build-native/librsrt.a (build.sh native), rebuilt when stale.
tinyrust_rsrt() {
	local r=$1 a=$1/runtime/librsrt.a
	_rsrt_stale() { [[ ! -f $1 ]] || [[ -n $(find "$r/runtime" -maxdepth 1 \( -name '*.c' -o -name '*.h' -o -name build.sh \) -newer "$1") ]]; }
	if [[ $TINYRUST_RUNNER == native ]] && _rsrt_stale "$a"; then
		a=$r/runtime/build-native/librsrt.a
		if _rsrt_stale "$a"; then
			sh "$r/runtime/build.sh" native "$r/runtime/build-native" >&2 || return 1
		fi
	fi
	echo "$a"
}
