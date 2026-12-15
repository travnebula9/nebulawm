#!/bin/bash
# Battery notification daemon — polls every 60s, notifies at threshold crossings.

BATTERY_LOW=15
BATTERY_CRITICAL=5
COOLDOWN=300
LAST_LOW=0
LAST_CRITICAL=0

check_cooldown() {
    local key="$1"
    local now
    now=$(date +%s)
    local last=0
    case "$key" in
        low) last="$LAST_LOW" ;;
        critical) last="$LAST_CRITICAL" ;;
        *) return 1 ;;
    esac
    if [ "$last" -gt 0 ] && [ $((now - last)) -lt "$COOLDOWN" ]; then
        return 1
    fi
    case "$key" in
        low) LAST_LOW="$now" ;;
        critical) LAST_CRITICAL="$now" ;;
    esac
    return 0
}

while true; do
    bat=$(cat /sys/class/power_supply/BAT*/capacity 2>/dev/null | head -1)
    status=$(cat /sys/class/power_supply/BAT*/status 2>/dev/null | head -1)

    if [ -n "$bat" ] && [ "$status" = "Discharging" ]; then
        if [ "$bat" -le "$BATTERY_CRITICAL" ]; then
            check_cooldown critical && \
                notify-send -u critical "Critical Battery" "${bat}% — plug in immediately"
        elif [ "$bat" -le "$BATTERY_LOW" ]; then
            check_cooldown low && \
                notify-send -u normal "Low Battery" "${bat}% — consider charging soon"
        fi
    fi

    sleep 60
done
