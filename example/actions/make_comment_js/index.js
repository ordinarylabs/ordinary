function main(params, claims) {
    console.debug("params: ", JSON.stringify(params), ", claims: ", JSON.stringify(claims));

    const post = Ordinary.getPostObject(8, params.post_uuid);

    if (post) {
        console.debug("post: ", JSON.stringify(post));

        const uuid = Ordinary.insertComment({
            reference: params.post_uuid,
            body: params.body,
            author: claims.user
        });

        console.debug("comment uuid: ", uuid);
        return uuid;
    }

    throw new Error("no post.");
}
