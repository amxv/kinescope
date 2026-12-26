---
title: Privacy
description: What a clip holds, where it goes and when kine uses the network.
order: 13
category: Reference
---

## What a clip holds

Everything that is on the display while you record. That includes messages, notifications and whatever else is open, not only the app you mean to show. With `--microphone` or `--system-audio` it also holds what you and others say. While an app has [switched the microphone off](/docs/embedding#switch-the-microphone), its track is silent, and what was said then is in no file. With `--system-audio`, what the computer plays is still recorded.

If you [record a page](/docs/browsers), only that page is in the clip, but also its text and the addresses it went to, in full.

Look at a clip before you share it, or give it to an agent that sends pictures to a model.

## Where it goes

Into the folder you name, and nowhere else. kine doesn't upload anything, has no account and collects no statistics. It never deletes clips either, so remove those you no longer need.

## When it uses the network

Only for `kine upgrade`, and for automatic updates if you turned them on. Both ask GitHub for the latest release and download it.

With `--browser`, kine connects to the address you give it, which is usually on your own computer.

## What it asks for on a Mac

Permission to record the screen, and with `--microphone` the microphone. It notes clicks only if the app that runs it may already watch input, and never asks for that. It never records what you type.

## Inside another app

A kine that is part of an app records only when that app started it, so no other program can use the app's permission through it.
