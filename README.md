hello
Overview: This is an exploration hypothesis for better context management for coding agents
          The main idea is to reduce the amt of unnecessary information occupying a models context windows,
          while retaining the detains needed for its current task. The main idea arose from smaller local models
          hitting a wall at the size of the context window. But even for a smaller context window the information 
          stored in the window is mostly not usefull.
          So the major theoretical idea is to find a layered approach to storing and condensing and managing context for a coding based agent


Problem Statement:Coding agents operate over increasingly long interaction sequences and through these they accumulate a lot of source code
                  tool outputs, executing traces,debugging history and chat interactions itself.
                  As these interactions progress as they do during a coding session, the window becomes a mixture of information with varying degree of relevance
                  redundancy and temporal significance. Previously usefull information often remains in the active context long after its relevance has diminished,
                  while critical project constraints that were defined during the start of the project are forgotten 
                  Now the most simple solution is to throw more resources at the problem and make the window larger but this dosent really address the issue at hand,
                  and it skips what the solution intends to solve it for "local models" . So the problem is to get good utilisation out of ur context window no matter how big or small


