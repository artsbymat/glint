---
excalidraw-plugin: parsed
tags: [excalidraw]
---
# Excalidraw Data

## Text Elements
%%
## Drawing
```json
{
  "type": "excalidraw",
  "version": 2,
  "elements": [
    {
      "type": "rectangle", "id": "start", "seed": 23,
      "x": 0, "y": 0, "width": 80, "height": 60,
      "backgroundColor": "#d0ebff", "fillStyle": "solid",
      "strokeWidth": 2, "roughness": 1,
      "boundElements": [{"type": "arrow", "id": "route"}]
    },
    {
      "type": "rectangle", "id": "end", "seed": 45,
      "x": 300, "y": 100, "width": 80, "height": 60,
      "backgroundColor": "#d3f9d8", "fillStyle": "solid",
      "strokeWidth": 2, "roughness": 1,
      "boundElements": [{"type": "arrow", "id": "route"}]
    },
    {
      "type": "arrow", "id": "route", "seed": 12,
      "x": 86, "y": 30, "width": 208, "height": 100,
      "points": [[0,0],[84,0],[84,100],[208,100]],
      "elbowed": true, "strokeWidth": 2, "roughness": 1,
      "startBinding": {"mode": "orbit", "elementId": "start", "fixedPoint": [0.5,0.5]},
      "endBinding": {"mode": "orbit", "elementId": "end", "fixedPoint": [0.5,0.5]},
      "startArrowhead": null, "endArrowhead": "triangle",
      "boundElements": [{"type": "text", "id": "label"}]
    },
    {
      "type": "text", "id": "label", "containerId": "route",
      "text": "Flow", "originalText": "Flow", "rawText": "Flow",
      "fontSize": 20, "fontFamily": 5, "lineHeight": 1.25,
      "textAlign": "center", "verticalAlign": "middle",
      "x": 148.21002197265625, "y": 67.5, "width": 43.5799560546875, "height": 25
    }
  ],
  "appState": {"viewBackgroundColor": "#ffffff"},
  "files": {}
}
```
%%
