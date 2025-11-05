<header>
    <div class="mac-traffic-lights">
        <span></span><span></span><span></span>
    </div>
</header>

<style>
    header > div {
        display: flex;
        align-items: center;
    }

    header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        height: 65px;
        border-bottom: 1px solid lightgrey;
        padding: 0 4px;
    }

    .mac-traffic-lights {
        position: fixed;
        top: 13px;
        left: 13px;
    }
    .mac-traffic-lights > span {
        width: 13px;
        height: 13px;
        border-radius: 100%;
        background-color: lightgrey;
        margin-right: 7px;
    }
</style>
