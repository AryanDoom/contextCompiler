# contextCompiler

## Overview

This is an exploration of a hypothesis around better context management for coding agents.

The main idea is to reduce the amount of unnecessary information occupying a model's context window while retaining the details needed for its current task.

This idea initially came from observing smaller local models hitting the limits of their context windows rather quickly. However, the problem isn't exclusive to smaller models. Even with larger context windows, a significant amount of the information stored is often redundant or no longer useful.

The theoretical approach is to explore a layered system for storing, condensing and managing context throughout a coding session.

## Problem Statement

Coding agents operate over increasingly long interaction sequences. Throughout these interactions, they accumulate source code, tool outputs, execution traces, debugging history and conversational context.

As a coding session progresses, the context window becomes a mixture of information with varying degrees of relevance, redundancy and temporal significance. Previously useful information often remains in the active context long after its relevance has diminished, while critical project constraints and decisions established earlier in the session can get buried or eventually lost.

The most straightforward solution is to throw more resources at the problem by increasing the available context window. However, this doesn't really address the underlying issue, and it also overlooks one of the primary motivations behind this project: making better use of the limited context windows available to local models.

The problem, therefore, is to achieve better utilisation of the available context window, regardless of its size.
