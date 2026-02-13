<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<script lang="ts">
    import * as echarts from "echarts";
    import {onMount} from "svelte";

    const charts = [
        {
            title: {
                text: "Referer of a Website",
                subtext: "Fake Data",
                left: "center",
            },
            tooltip: {
                trigger: "item",
            },
            legend: {
                orient: "vertical",
                left: "left",
            },
            series: [
                {
                    name: "Access From",
                    type: "pie",
                    radius: "50%",
                    data: [
                        {value: 1048, name: "Search Engine"},
                        {value: 735, name: "Direct"},
                        {value: 580, name: "Email"},
                        {value: 484, name: "Union Ads"},
                        {value: 300, name: "Video Ads"},
                    ],
                    emphasis: {
                        itemStyle: {
                            shadowBlur: 10,
                            shadowOffsetX: 0,
                            shadowColor: "rgba(0, 0, 0, 0.5)",
                        },
                    },
                },
            ],
        },
        {
            xAxis: {
                type: "category",
                data: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
            },
            yAxis: {
                type: "value",
            },
            series: [
                {
                    data: [150, 230, 224, 218, 135, 147, 260],
                    type: "line",
                },
            ],
        },
        {
            xAxis: {
                type: "category",
                data: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
            },
            yAxis: {
                type: "value",
            },
            series: [
                {
                    data: [120, 200, 150, 80, 70, 110, 130],
                    type: "bar",
                },
            ],
        },
    ];

    onMount(() => {
        charts.forEach((opt, i) => {
            const chart = echarts.init(
                document.getElementById(`chart-${i}`),
                null,
                {
                    renderer: "svg",
                },
            );

            chart.setOption(opt);
        });
    });
</script>

<section id="metrics">
    <h1>Metrics</h1>

    <section id="charts">
        <!-- eslint-disable-next-line @typescript-eslint/no-unused-vars -->
        {#each charts as _, i (i)}
            <div class="chart" id={`chart-${i}`}></div>
        {/each}
    </section>
</section>

<section class="right">
    <div class="right-header">
        <h5>Dashboards</h5>
        <button class="add">Add +</button>
    </div>

    <ul>
        <li>
            <button class="nostyle">Dashboard 1</button>
        </li>
    </ul>
</section>

<style>
    section#metrics {
        width: calc(100vw - 297px - 40px - 226px);
        height: calc(100vh - 41px);
        padding: 0 20px;
    }

    section#charts {
        display: flex;
        flex-wrap: wrap;
    }

    .chart {
        height: 350px;
        width: calc(50% - 20px);
    }

    .right {
        width: 225px;
        height: calc(100vh - 41px);
        overflow-y: auto;
        border-left: 1px solid lightgrey;
    }

    .right-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 4px 12px;
    }

    ul {
        margin: 0;
    }

    ul > li > button {
        font-size: 12px;
    }
</style>
