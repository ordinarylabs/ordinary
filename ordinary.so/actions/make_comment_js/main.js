export function main(params, claims) {
    const post = Ordinary.getPostContent(8, params.post_uuid);

    if (post) {
        const uuid = Ordinary.insertCommentModel({
            reference: params.post_uuid,
            body: params.body,
            author: claims.user
        });

        let posts = Ordinary.queryCommentModel(1, 2, params.post_uuid);
        console.log(JSON.stringify(posts));

        return uuid;
    }


    throw new Error(`no post matching uuid: ${params.post_uuid}`);
}
