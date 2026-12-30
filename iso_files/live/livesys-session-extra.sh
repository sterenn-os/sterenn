#!/usr/bin/bash
# Live session only: what livesys runs at boot, once it has made the live user
usermod -c "Sterenn OS User" liveuser
hostnamectl hostname sterenn
timedatectl set-timezone UTC
