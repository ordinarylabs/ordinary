<section id="left">
    <h4>Static</h4>
    <div>
        <button>Content</button>
        <button class="nostyle">Assets</button>
    </div>
</section>

<style>
    #left {
        width: 225px;
        height: calc(100vh - 41px);
        border-right: 1px solid lightgrey;
        overflow-y: scroll;
    }
    #left > div {
        display: flex;
        padding: 8px 4px;
        border-bottom: 1px solid lightgrey;
        border-top: 1px solid lightgrey;
    }

    h4 {
        margin-left: 4px;
    }

    button {
        font-size: 11px;
    }
</style>
